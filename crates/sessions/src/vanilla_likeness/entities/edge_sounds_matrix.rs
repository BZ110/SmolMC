//! `entities::edge_sounds_matrix` — bounded sound-id membership matrices for
//! the six SmolMC-summonable kinds (Awaiting validation).
//!
//! The slice's core question (coverage-ledger M126): a spawned mob's sound
//! event ids must lie in its species' sound set, and for the two kinds with
//! sound-variant registries (cow, pig — `Registries.COW_SOUND_VARIANT` /
//! `PIG_SOUND_VARIANT`) the observed id must be CONSISTENT WITH the variant
//! the mob actually drew. Single RNG outcomes are excluded by design: which
//! variant a summon draws (`Registry.getRandom` in
//! `Cow/Pig.finalizeSpawn`) is never predicted; instead the SYNCHED sound
//! variant metadata (cow index 19, pig index 20; pairing carries non-default
//! values only, and CLASSIC is the define-time default) acts as the oracle,
//! so every id assertion is exact-with-oracle or set membership.
//!
//! Scenarios:
//! - T1 `ambient_ids_match_...`: five ambient-carrying kinds in a ring plus
//!   the creeper inside attack range; one 1020-tick window; each of the five
//!   emits its first ambient (guaranteed bound, `Mob.baseTick`), variant-
//!   oracle-consistent; the creeper emits NONE (`Mob.getAmbientSound` null
//!   default) — negative with a creeper hurt-sound control in the same
//!   scenario and window.
//! - T2 hurt matrix: one hit per kind; hurt id/source/volume/pitch.
//! - T3 death matrix: sword kill per kind; death id/source/volume/pitch with
//!   the EntityEvent 3 as the kill's positive evidence.
//! - T7 step matrix (zombie representative): the deterministic chase of a
//!   survival player makes `entity.zombie.step` (0.15, 1.0, HOSTILE) the one
//!   species step sound reachable end to end.
//!
//! See `edge_sounds_support.rs` for the shared id tables and their unz/
//! citations, and `docs/vanilla-likeness/areas/entities-edge_sounds.md` for
//! the full source matrix, traps and LIMITS.

use super::edge_sounds_support::*;
use super::edge_spawn_support::*;
use super::edge_sync_support::{cmd, pairing_data};
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};

/// Ring of five positions 7.0 blocks from `HOME` (inside the 16-block
/// `SoundEvent.getRange` broadcast radius for volume >= 1), pairwise 7.0
/// apart, for the ambient-carrying kinds.
const RING: [([f64; 3], &str); 5] = [
    ([7.5, 64.0, 0.5], "cow"),
    ([4.0, 64.0, 6.562], "pig"),
    ([-3.0, 64.0, 6.562], "sheep"),
    ([-6.5, 64.0, 0.5], "zombie"),
    ([-3.0, 64.0, -5.562], "skeleton"),
];

/// The creeper sits 2.83 blocks from `HOME`: inside attack range so the
/// control hit needs no player movement, still far outside the 3-block
/// swell band for any backend where it acquires no target (a creative
/// observer is not `canBeSeenAsEnemy` on stock; SmolMC collects survival
/// targets only).
const CREEPER_POS: [f64; 3] = [3.33, 64.0, 0.5];

/// Six reach positions, all 2.83 blocks from `HOME` (attack range) and at
/// least 2.16 blocks from each other.
const REACH: [([f64; 3], &str); 6] = [
    ([3.33, 64.0, 0.5], "cow"),
    ([-2.33, 64.0, 0.5], "pig"),
    ([0.5, 64.0, 3.33], "sheep"),
    ([0.5, 64.0, -2.33], "zombie"),
    ([2.5, 64.0, 2.5], "skeleton"),
    ([-1.5, 64.0, -1.5], "creeper"),
];

/// Summons one kind at `pos` with `{NoAI:1b}` and returns (id, sound-variant
/// name drawn). For cow/pig the name comes from the synched sound-variant
/// metadata (`classic` when the pairing carries no index 19/20 entry, i.e.
/// the define-time default); other kinds return an empty string. NoAI keeps
/// stock mobs stationary inside the sound range; a backend that ignores the
/// tag is covered by the position tolerances and the LIMITS note.
async fn summon_with_variant(b: &Backend, c: &Client, kind: &str, pos: [f64; 3]) -> (i32, String) {
    let mark = c.mark();
    let s = summon(b, c, kind, pos, "{NoAI:1b}").await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let variant = if variant_registry(kind).is_some() {
        variant_from_events(c, &ev, kind, s.id)
    } else {
        String::new()
    };
    (s.id, variant)
}

/// One hit on `id`: attack packet + client tick end, settled, then 3 ticks.
async fn hit_once(b: &Backend, c: &Client, id: i32) {
    c.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
}

/// Moves the observer to 2.0 blocks from `id` (on the line to `from`) when
/// farther than 2.5 blocks, so a follow-up attack is in reach even on a
/// backend that ignores NoAI and lets the mob wander.
async fn close_in(b: &Backend, c: &Client, id: i32, from: [f64; 3]) {
    let (mpos, cpos) = {
        let st = c.st();
        (
            st.entities.get(&id).map(|e| e.pos),
            st.position.unwrap_or(from),
        )
    };
    let Some(mp) = mpos else { return };
    let d = hdisp(mp, cpos);
    if d > 2.5 {
        let t = 2.0 / d;
        let np = [
            mp[0] + (cpos[0] - mp[0]) * t,
            mp[1],
            mp[2] + (cpos[2] - mp[2]) * t,
        ];
        c.move_to(np, true);
        c.send(out::client_tick_end());
        b.quiet().await;
    }
}

/// VANILLA: `world/entity/Mob.java` `baseTick`: `if (this.isAlive() &&
/// this.random.nextInt(1000) < this.ambientSoundTime++) { reset; playAmbientSound(); }`
/// with `ambientSoundTime` starting at 0 for a fresh entity — the first
/// ambient of a spawned mob is guaranteed within 1001 baseTicks (the counter
/// exceeds any `nextInt(1000)` roll by its 1000th increment); the 1020-tick
/// window adds the spawn-tick offset and chunk granularity. The event id is
/// `getAmbientSound()`: for cow/pig the drawn sound-variant set
/// (`AbstractCow.getAmbientSound` / `Pig.getAmbientSound` ->
/// `getSoundSet().ambientSound()`), for sheep/zombie/skeleton the fixed ids
/// (`Sheep.java:204`, `Zombie.java:312`, `Skeleton.java:74`). The creeper has
/// NONE: `Mob.getAmbientSound` returns null (`Mob.java:411-413`) and
/// `Creeper` never overrides it, so `makeSound(null)` sends nothing.
/// `makeSound` -> `playSound(event, getSoundVolume(), getVoicePitch())`:
/// volume 0.4 for the cow (`AbstractCow.getSoundVolume`), 1.0 for the rest
/// (`LivingEntity.getSoundVolume`); pitch `(r1-r2)*0.2+1.0` strictly inside
/// (0.8, 1.2) (`LivingEntity.getVoicePitch`). Source NEUTRAL for animals
/// (`Entity.getSoundSource` default), HOSTILE for monsters
/// (`Monster.getSoundSource`). Broadcast range 16 blocks
/// (`SoundEvent.getRange`), position quantised `(int)(coord*8)`
/// (`ClientboundSoundPacket`).
/// PATH: summon -> baseTick each tick -> ambientSoundTime crosses the roll ->
///   ClientboundSoundPacket to players within 16 blocks.
/// EXPECT: within the window each of cow/pig/sheep/zombie/skeleton emits
///   >= 1 ambient whose id equals the variant-oracle id exactly (the synched
///   variant index 19/20 names the drawn set; absent => classic), with the
///   species volume/source and a voice pitch; the creeper emits no sound at
///   its position except the one hurt control hit landed in this same
///   scenario and window (positive evidence its sound pipeline and range
///   work).
/// WHY: per-seed guarantee (1001 baseTicks) + exact variant oracle; the
///   negative is attributed by position because the creeper has no ambient
///   id in any registry (a backend inventing one fails the repertoire check).
/// DETECTS: ambient sounds never sent; wrong species/variant id; volume not
///   0.4 for the cow; wrong source category; pitch outside (0.8, 1.2); a
///   creeper ambient (any id outside {hurt, death, primed}) at its position.
/// LIMITS: stock witnesses keep every mob stationary via `{NoAI:1b}`; a
///   backend that ignores NoAI lets mobs wander out of the 16-block sound
///   range over 1000+ ticks, which could turn the existence rows into false
///   ENV failures for an ambient-capable backend (SmolMC today emits no
///   ambient at all, so its first failure is the designed MISSING row).
///   Only the first sound per kind is required; the inter-sound cadence is
///   owned by `edge_sounds_cadence`. The creeper control is positioned
///   inside attack range (2.83 blocks) precisely so no player movement is
///   needed; on stock the observer never moves in this scenario.
async fn scenario_ambient_variant_membership(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mark = c.mark();
    let mut ids: Vec<(&str, i32, [f64; 3])> = Vec::new();
    let mut variants: Vec<(&str, String)> = Vec::new();
    for (pos, kind) in RING {
        let (id, variant) = summon_with_variant(b, &c, kind, pos).await;
        ids.push((kind, id, pos));
        variants.push((kind, variant));
    }
    let (creeper_id, _) = summon_with_variant(b, &c, "creeper", CREEPER_POS).await;

    // Positive control inside the same window: the creeper's hurt pipeline
    // works before asserting it emits no ambient sound.
    hit_once(b, &c, creeper_id).await;

    // 51 x 20 = 1020 ticks >= the 1001-baseTick first-ambient guarantee
    // (the mark precedes the last summons and the control hit).
    for _ in 0..51 {
        b.tick_bulk(20).await;
    }
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits = sound_hits(&ev);

    let mut failures: Vec<String> = Vec::new();
    for (kind, want_source, want_volume) in [
        ("cow", SRC_NEUTRAL, 0.4f32),
        ("pig", SRC_NEUTRAL, 1.0f32),
        ("sheep", SRC_NEUTRAL, 1.0f32),
        ("zombie", SRC_HOSTILE, 1.0f32),
        ("skeleton", SRC_HOSTILE, 1.0f32),
    ] {
        let (_, id, pos) = *ids.iter().find(|(k, ..)| *k == kind).unwrap();
        let variant = variants.iter().find(|(k, _)| *k == kind).unwrap().1.clone();
        let amb = hits_named(&hits, sound_ids(kind, "ambient"));
        if amb.is_empty() {
            failures.push(format!(
                "{kind} #{id}: Mob.baseTick guarantees the first ambient within 1001 \
                 baseTicks (nextInt(1000) <= 999 < the counter after 1000 increments); \
                 no {} ambient id reached the observer within the window",
                sound_ids(kind, "ambient").join("/")
            ));
            continue;
        }
        // Variant-oracle consistency: the drawn variant (synched index
        // 19/20, classic when absent) names the exact ambient id.
        let expect = match (kind, variant.as_str()) {
            ("cow", "moody") => "entity.cow_moody.ambient",
            ("cow", _) => "entity.cow.ambient",
            ("pig", "mini") => "entity.pig_mini.ambient",
            ("pig", "big") => "entity.pig_big.ambient",
            ("pig", _) => "entity.pig.ambient",
            _ => sound_ids(kind, "ambient")[0],
        };
        for h in &amb {
            if h.name != expect {
                failures.push(format!(
                    "{kind} #{id}: drawn variant '{variant}' requires {expect}; got '{}' \
                     at tick {}",
                    h.name, h.tick
                ));
            }
            if h.source != want_source {
                failures.push(format!(
                    "{kind} #{id}: {expect} source {} (expected {want_source})",
                    h.source
                ));
            }
            if h.volume != want_volume {
                failures.push(format!(
                    "{kind} #{id}: {expect} volume {} (expected {want_volume})",
                    h.volume
                ));
            }
            if !voice_pitch_ok(h.pitch) {
                failures.push(format!(
                    "{kind} #{id}: {expect} pitch {} outside the adult getVoicePitch range (0.8, 1.2)",
                    h.pitch
                ));
            }
            if let Some(p) = h.pos {
                let d = pos_disp(p, pos);
                if d > 0.5 {
                    failures.push(format!(
                        "{kind} #{id}: {expect} position {p:?} is {d:.3} blocks from the \
                         summon position {pos:?} (quantisation alone is <= 0.125)"
                    ));
                }
            }
        }
    }

    // Creeper negative: every sound positioned at the creeper must belong to
    // its real repertoire {hurt, death, primed} (`Creeper.java:140` primed,
    // `:166-172` hurt/death) — and the control hurt is the one expected hit.
    let near: Vec<&SoundHit> = hits
        .iter()
        .filter(|h| h.pos.map_or(false, |p| pos_disp(p, CREEPER_POS) <= 2.0))
        .collect();
    let repertoire = [
        "entity.creeper.hurt",
        "entity.creeper.death",
        "entity.creeper.primed",
    ];
    for h in &near {
        if !repertoire.contains(&h.name.as_str()) {
            failures.push(format!(
                "creeper #{creeper_id}: sound '{}' at the creeper position is outside its \
                 repertoire — `Mob.getAmbientSound` returns null for the creeper, so no \
                 ambient id may ever be emitted from it",
                h.name
            ));
        }
    }
    let control_hurts = near
        .iter()
        .filter(|h| h.name == "entity.creeper.hurt")
        .count();
    if control_hurts != 1 {
        failures.push(format!(
            "creeper #{creeper_id}: expected exactly 1 control entity.creeper.hurt; got \
             {control_hurts}"
        ));
    }
    // R3 (gate-2): `SoundEntity` hits decode with `pos: None` (no position
    // field) and the position filter above would silently drop them. Every
    // sound expected in this window is position-attributable (ambient =
    // quantised summon position; the control hurt = quantised position), so
    // an unattributable SoundEntity in the window is a FAILURE, not a free
    // pass. If a future implementation anchors ambient sounds by entity
    // (`ClientboundSoundEntityPacket`), this scenario must grow anchor-id
    // attribution rather than keep dropping them.
    let unattributed: Vec<String> = hits
        .iter()
        .filter(|h| h.pos.is_none())
        .map(|h| h.name.clone())
        .collect();
    if !unattributed.is_empty() {
        failures.push(format!(
            "window contains {} unattributable SoundEntity hit(s) (no position): {:?}",
            unattributed.len(),
            unattributed
        ));
    }
    assert!(
        failures.is_empty(),
        "ambient sound-variant membership rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.hurtServer` full-damage branch -> `Mob.playHurtSound`
/// (which also resets the ambient timer) -> `makeSound(getHurtSound(source))`
/// -> `playSound(event, getSoundVolume(), getVoicePitch())`. Hurt ids:
/// variant-consistent for cow/pig (`AbstractCow/Pig.getHurtSound`), fixed for
/// the rest (`Sheep.java:209`, `Zombie.java:317`, `Skeleton.java:79`,
/// `Creeper.java:166`). Volume 0.4 cow / 1.0 others; source NEUTRAL animals /
/// HOSTILE monsters; pitch strictly (0.8, 1.2); position quantised at the
/// mob. A single bare-hand hit (1 damage) lands on every kind (all have more
/// than 1 health), so no kind dies here: the absence of EntityEvent 3 and of
/// any death id is part of the row.
/// PATH: summon -> attack packet -> hurtServer -> ClientboundSoundPacket.
/// EXPECT: per kind, exactly one hurt packet whose id equals the
/// variant-oracle hurt id, with the species source/volume and a voice pitch,
/// positioned at the mob; no death packet, no EntityEvent 3.
/// WHY: exact-with-oracle; the hit is landed evidence (DamageEvent + hurt
/// packet in the same window).
/// DETECTS: missing hurt sound, wrong species/variant id, wrong source,
///   cow volume not 0.4, pitch outside (0.8, 1.2), hurt sound on a hit that
///   dealt no damage.
/// LIMITS: position tolerance 2.0 blocks covers a backend that ignores NoAI
///   (stock expects the quantised summon position within the quantisation
///   error); mobs are punched within a few ticks of summoning so wander drift
///   stays bounded.
async fn scenario_hurt_membership(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mut failures: Vec<String> = Vec::new();
    for (pos, kind) in REACH {
        let (id, variant) = summon_with_variant(b, &c, kind, pos).await;
        let mark = c.mark();
        hit_once(b, &c, id).await;
        let ev = c.events_since(mark);
        let hits = sound_hits(&ev);
        let expect = match (kind, variant.as_str()) {
            ("cow", "moody") => "entity.cow_moody.hurt",
            ("cow", _) => "entity.cow.hurt",
            ("pig", "mini") => "entity.pig_mini.hurt",
            ("pig", "big") => "entity.pig_big.hurt",
            ("pig", _) => "entity.pig.hurt",
            _ => sound_ids(kind, "hurt")[0],
        };
        let want_source = if matches!(kind, "zombie" | "skeleton" | "creeper") {
            SRC_HOSTILE
        } else {
            SRC_NEUTRAL
        };
        let want_volume = if kind == "cow" { 0.4 } else { 1.0 };
        if damage_ticks(&ev, id).is_empty() {
            failures.push(format!(
                "{kind} #{id}: no DamageEvent — the hit never landed"
            ));
            continue;
        }
        let hurt = hits_named(&hits, sound_ids(kind, "hurt"));
        if hurt.len() != 1 {
            failures.push(format!(
                "{kind} #{id}: expected exactly 1 hurt packet ({}), got {}:\n{}",
                expect,
                hurt.len(),
                fmt_events(&ev)
            ));
            continue;
        }
        let h = hurt[0];
        if h.name != expect {
            failures.push(format!(
                "{kind} #{id}: drawn variant '{variant}' requires {expect}; got '{}'",
                h.name
            ));
        }
        if h.source != want_source {
            failures.push(format!(
                "{kind} #{id}: hurt source {} != {want_source}",
                h.source
            ));
        }
        if h.volume != want_volume {
            failures.push(format!(
                "{kind} #{id}: hurt volume {} != {want_volume}",
                h.volume
            ));
        }
        if !voice_pitch_ok(h.pitch) {
            failures.push(format!(
                "{kind} #{id}: hurt pitch {} outside (0.8, 1.2)",
                h.pitch
            ));
        }
        if let Some(p) = h.pos {
            let d = pos_disp(p, pos);
            if d > 2.0 {
                failures.push(format!(
                    "{kind} #{id}: hurt position {p:?} is {d:.3} blocks from {pos:?}"
                ));
            }
        }
        let death = hits_named(&hits, sound_ids(kind, "death"));
        if !death.is_empty() || entity_events(&ev, id).iter().any(|(_, e)| *e == 3) {
            failures.push(format!(
                "{kind} #{id}: a 1-damage hit must not kill: death sounds/death event present"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "hurt sound membership rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: lethal hit -> `LivingEntity.hurtServer` dead branch:
/// `makeSound(getDeathSound())` (volume `getSoundVolume`, pitch
/// `getVoicePitch`) + `playSecondaryHurtSound` (thorns only) + `die` ->
/// `broadcastEntityEvent(3)`. Death ids: variant-consistent cow/pig, fixed
/// elsewhere (`Sheep.java:214`, `Zombie.java:322`, `Skeleton.java:84`,
/// `Creeper.java:171`).
/// PATH: summon -> Strength (`effect give @s minecraft:strength 120 9 true`;
/// SmolMC's equal-damage re-hit gate is wall-clock based — `accepts_damage`,
/// `mobs.rs:289-294` — so the first hit must be lethal there; amp 9 gives
/// 31 attack damage via `melee_bonus` = 3 x (amp + 1), `effects.rs:399-405`)
/// -> diamond-sword hits (11-tick spacing keeps every hit in the full-damage
/// branch where multi-hit is still needed: `damageCooldownTime > 10` rejects
/// or weakens closer hits, `LivingEntity.java:1293-1307`) -> death packet.
/// EXPECT: per kind, EntityEvent 3 exactly once (the kill happened) and
///   every death packet in the window is the variant-oracle death id with
///   the species source/volume and a voice pitch; every hurt packet seen on
///   the way is id-correct too.
/// WHY: EntityEvent 3 is the positive evidence the kill executed; the death
///   sound rides the same `hurtServer` call, so its presence with event 3
///   proves the death-sound branch ran.
/// DETECTS: missing death sound, wrong species/variant id, cow death volume
///   not 0.4, wrong source, hurt/death id mix-ups on the killing blow.
/// LIMITS: position is not asserted here (knockback + possible wander across
///   the kill loop moves the mob between hits); the sword is the harness
///   fixture `diamond_sword` — damage magnitude is deliberately not part of
///   this contract, only that the kill completes within 25 hits.
async fn scenario_death_membership(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    b.set_hotbar_slots(&c, OP, &[(0, "diamond_sword", 1)]).await;
    // Strength makes the FIRST hit lethal on both backends. SmolMC gates
    // equal-damage re-hits by a wall-clock window (`accepts_damage`,
    // `mobs.rs:289-294`: `now >= hurt_until || damage > last_damage` with
    // `hurt_until = now + 500ms`), which virtual-time tests cannot span;
    // `melee_bonus` = 3 x (amp + 1) (`effects.rs:399-405`, matching
    // `MobEffects.STRENGTH`'s ADD_VALUE 3.0) so amp 9 gives 31 attack
    // damage from bare hands — above every kind's 20 max health. Stock
    // honours the effect through the attribute system; the kill loop below
    // works with or without one-shot damage there.
    cmd(
        b,
        &c,
        "effect give @s minecraft:strength 120 9 true",
        "commands.effect.give.success.single",
    )
    .await;
    let mut failures: Vec<String> = Vec::new();
    for (pos, kind) in REACH {
        let (id, variant) = summon_with_variant(b, &c, kind, pos).await;
        let mark = c.mark();
        let mut dead = false;
        for _ in 0..25 {
            if entity_events(&c.events_since(mark), id)
                .iter()
                .any(|(_, e)| *e == 3)
            {
                dead = true;
                break;
            }
            close_in(b, &c, id, HOME).await;
            hit_once(b, &c, id).await;
            b.tick(8).await;
        }
        b.quiet().await;
        let ev = c.events_since(mark);
        if !dead && !entity_events(&ev, id).iter().any(|(_, e)| *e == 3) {
            failures.push(format!(
                "{kind} #{id}: no EntityEvent 3 within 25 sword hits — the kill never \
                 happened:\n{}",
                fmt_events(&ev)
            ));
            continue;
        }
        let hits = sound_hits(&ev);
        let expect = match (kind, variant.as_str()) {
            ("cow", "moody") => "entity.cow_moody.death",
            ("cow", _) => "entity.cow.death",
            ("pig", "mini") => "entity.pig_mini.death",
            ("pig", "big") => "entity.pig_big.death",
            ("pig", _) => "entity.pig.death",
            _ => sound_ids(kind, "death")[0],
        };
        let want_source = if matches!(kind, "zombie" | "skeleton" | "creeper") {
            SRC_HOSTILE
        } else {
            SRC_NEUTRAL
        };
        let want_volume = if kind == "cow" { 0.4 } else { 1.0 };
        let deaths = hits_named(&hits, sound_ids(kind, "death"));
        if deaths.len() != 1 {
            failures.push(format!(
                "{kind} #{id}: expected exactly 1 death packet ({expect}), got {}:\n{}",
                deaths.len(),
                fmt_events(&ev)
            ));
            continue;
        }
        let h = deaths[0];
        if h.name != expect {
            failures.push(format!(
                "{kind} #{id}: drawn variant '{variant}' requires {expect}; got '{}'",
                h.name
            ));
        }
        if h.source != want_source {
            failures.push(format!(
                "{kind} #{id}: death source {} != {want_source}",
                h.source
            ));
        }
        if h.volume != want_volume {
            failures.push(format!(
                "{kind} #{id}: death volume {} != {want_volume}",
                h.volume
            ));
        }
        if !voice_pitch_ok(h.pitch) {
            failures.push(format!(
                "{kind} #{id}: death pitch {} outside (0.8, 1.2)",
                h.pitch
            ));
        }
        let hurt_expect = expect.replacen(".death", ".hurt", 1);
        for hurt in hits_named(&hits, sound_ids(kind, "hurt")) {
            if hurt.name != hurt_expect {
                failures.push(format!(
                    "{kind} #{id}: hurt packet '{}' on the way to death is not the \
                     variant's hurt id {hurt_expect}",
                    hurt.name
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "death sound membership rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `Zombie.playStepSound` (`Zombie.java:339-341`) plays
/// `getStepSound()` = `SoundEvents.ZOMBIE_STEP` (`entity.zombie.step`) with
/// volume 0.15 and pitch exactly 1.0 while the zombie walks on the ground:
/// `Entity.applyMovementEmissionAndPlaySound` (`Entity.java:948-975`)
/// accumulates `moveDist += horizontal * 0.6` and fires
/// `vibrationAndSoundEffectsFromBlock` once `moveDist > nextStep` (initial
/// 1.0, `Entity.java:310`; then `(int)moveDist + 1`, `Entity.java:1356-1358`)
/// on a non-air supporting block while `onGround` — i.e. one step sound per
/// ~1.67 blocks walked. The zombie reaches a survival player through
/// `MeleeAttackGoal` at `MOVEMENT_SPEED 0.23` (`Zombie.createAttributes`),
/// so an 8-block gap produces several steps before it stops in melee range.
/// Target acquisition rolls 1/5 per tick (`NearestAttackableTargetGoal` via
/// `GoalSelector.tick`), so the window is a justified distribution bound:
/// P(no acquisition in 120 ticks) < (4/5)^100 = 0.8^100 ≈ 2.04e-10.
/// PATH: survival player at HOME; zombie summoned 8.0 blocks east ->
///   acquisition -> chase -> step sounds -> ClientboundSoundPacket.
/// EXPECT: at least one `entity.zombie.step` within 120 ticks, source
///   HOSTILE, volume 0.15, pitch exactly 1.0, positioned between 0.5 and 8.5
///   blocks from HOME (the chase corridor).
/// WHY: the chase is the only deterministic ground movement reachable for a
///   mob without NBT/AI control on every backend; the step cadence bound
///   (1.67 blocks/step) is far below the ~6 blocks the chase covers.
/// DETECTS: mob step sounds never sent; wrong id/volume/pitch/source; steps
///   attributed outside the chase corridor.
/// LIMITS: acquisition is an RNG roll (bound above); the zombie attacks the
///   survival player while closing (bounded damage, the test ends healthy);
///   only the zombie representative is wire-tested — the other species' step
///   sounds need AI-driven movement that no bounded, deterministic setup can
///   force (NoAI forbids movement; strolls/chases are random), and the
///   creeper/skeleton variants are documented in the area doc instead.
async fn scenario_zombie_step_while_chasing(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let mark = c.mark();
    let z = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "").await;
    let mut found: Option<SoundHit> = None;
    for _ in 0..6 {
        b.tick_bulk(20).await;
        b.quiet().await;
        let hits = sound_hits(&c.events_since(mark));
        if let Some(h) = hits_named(&hits, sound_ids("zombie", "step"))
            .into_iter()
            .next()
        {
            found = Some((*h).clone());
            break;
        }
    }
    // R2 (gate-2): in-scenario positive evidence of the step trigger. A
    // step sound fires only after ~1.67 blocks of horizontal ground
    // movement (`moveDist += horiz * 0.6` vs `nextStep` 1.0), so the
    // existence row below is only meaningful once the walk is PROVEN.
    // Two movement signals are accumulated (whichever the backend uses):
    //   - `MoveEntity` deltas (scale: `VecDeltaCodec.decode` = v / 4096),
    //   - `EntityPositionSync` absolute positions vs the summon point.
    let (mut dx, mut dz) = (0.0f64, 0.0f64);
    let mut sync_walked = 0.0f64;
    for e in &c.events_since(mark) {
        match &e.pkt {
            Cb::MoveEntity {
                id: mid,
                delta: Some(d),
                ..
            } if *mid == z.id => {
                dx += f64::from(d[0]) / 4096.0;
                dz += f64::from(d[2]) / 4096.0;
            }
            Cb::EntityPositionSync { id: mid, pos, .. } if *mid == z.id => {
                let d = ((pos[0] - 8.5).powi(2) + (pos[2] - 0.5).powi(2)).sqrt();
                if d > sync_walked {
                    sync_walked = d;
                }
            }
            _ => {}
        }
    }
    let walked = ((dx * dx + dz * dz).sqrt()).max(sync_walked);
    if walked < 1.67 {
        panic!(
            "trigger not established: the chasing zombie walked only {walked:.3} blocks \
             (< the 1.67-block step trigger threshold) within 120 ticks — no parity claim \
             (ENV/setup class; a step hit was{} observed):\n{}",
            if found.is_some() { "" } else { " NOT" },
            fmt_events(&c.events_since(mark))
        );
    }
    let Some(h) = found else {
        panic!(
            "the chasing zombie walks >= 1.67 blocks (PROVEN: {walked:.3} blocks walked, \
             one step-sound interval) within 120 ticks; no entity.zombie.step reached the \
             observer:\n{}",
            fmt_events(&c.events_since(mark))
        );
    };
    let mut failures: Vec<String> = Vec::new();
    if h.source != SRC_HOSTILE {
        failures.push(format!("step source {} != 5 (HOSTILE)", h.source));
    }
    if h.volume != 0.15 {
        failures.push(format!("step volume {} != 0.15", h.volume));
    }
    if h.pitch != 1.0 {
        failures.push(format!(
            "step pitch {} != 1.0 (explicit in playStepSound)",
            h.pitch
        ));
    }
    if let Some(p) = h.pos {
        let d = pos_disp(p, HOME);
        if !(0.5..=8.5).contains(&d) {
            failures.push(format!(
                "step position {p:?} is {d:.3} blocks from HOME (corridor 0.5..8.5)"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "zombie step row:\n{}\nhit {h:?}",
        failures.join("\n")
    );
    c.assert_healthy();
}

/// T8 — the pig EAT slot (fifth `PigSoundSet` field): membership of
/// `entity.{variant-set}.eat` per drawn variant + the variant-independent
/// baby set, fields exact.
/// VANILLA: `world/entity/animal/pig/Pig.java` `isFood:279-281`
/// (`ItemTags.PIG_FOOD` = carrot/potato/beetroot,
/// `VanillaItemTagsProvider.java:160`) -> `mobInteract:185-205` ->
/// `Animal.mobInteract:144-174` -> `playEatingSound` at `:156` (adult love
/// branch: `age == 0 && canFallInLove`) or `:164` (`canAgeUp` branch) ->
/// `Pig.playEatingSound:174-177` (`makeSound(getSoundSet().eatSound())`) ->
/// `LivingEntity.makeSound:1561-1566` -> `playSound(event,
/// getSoundVolume(), getVoicePitch())`: pig volume 1.0 (no override; only
/// `AbstractCow` overrides), source NEUTRAL 6 (pig is not hostile), adult
/// pitch (0.8, 1.2), baby +1.5 -> (1.3, 1.7) (`LivingEntity.java:2457-2458`).
/// ids: adult set registers `entity.{soundEventIdentifier}.eat` per variant
/// (`SoundEvents.java:2005`); baby set uses `PIG_EAT_BABY` =
/// `entity.baby_pig.eat` (`SoundEvents.java:1259`, used at `:2006`); the
/// five-field record with `eatSound` last: `PigSoundVariant.java:26`.
/// PATH: carrot in main hand -> summon adult (oracle variant via synched
/// index) -> INTERACT once -> exactly one adult eat id + source/volume/
/// pitch/position + negative (no other variant id in the window) -> summon
/// deep baby (+ synched baby-flag precondition evidence) -> INTERACT once
/// -> exactly one `entity.baby_pig.eat` + baby pitch band.
/// EXPECT: adult window: exactly one oracle-variant eat id, source 6
/// (NEUTRAL), volume 1.0, pitch inside (0.8, 1.2), position within 2.0
/// blocks of the pig, and NO other eat id (other variants OR the baby set)
/// in the window; baby window: exactly one `entity.baby_pig.eat`, source 6,
/// volume 1.0, pitch inside the baby range (1.3, 1.7), and NO adult eat id;
/// precondition: the synched baby flag (index 16) pairs true before the
/// baby rows.
/// WHY: eat is the fifth `PigSoundSet` slot and the only interaction-gated
/// slot of the variant sound sets — the adult id must follow the DRAWN
/// variant set and the baby id the fixed baby set, with the fields exactly
/// where `makeSound` puts them (`getSoundVolume`/`getVoicePitch`/
/// `getSoundSource`); the `{Age:-24000}` rig sidesteps both the one-tick
/// growth race and the `canAgeUp` feed gate (BABY SHAPE below).
/// DETECTS: eat emission never sent (ENT-edge_sounds-05); wrong
/// variant/baby id; set-mixing leaks (either window's negative); wrong
/// source/volume/pitch band; position drift; an uninterpretable baby
/// precondition (backend without an age model).
/// BABY SHAPE — why NOT `{Age:-1,AgeLocked:1b}` (trap-11 pattern): the
/// feed branch is gated on `canAgeUp()` = `isBaby && !isAgeLocked`
/// (`Animal.mobInteract:161`, `AgeableMob.java:225-227`), and the love
/// branch requires `age == 0` — so an Age-locked baby NEVER eats (probe
/// `sounds_probe4.log` shape 4: zero sounds). The baby here is
/// `{Age:-24000}` (= `getBabyStartAge`, `AgeableMob.java:260-262`): 24000
/// ticks from adulthood, so the one-tick growth race of a plain `Age:-1`
/// (`AgeableMob.aiStep:210-219`) cannot fire inside the window, and
/// feeding it calls `getSpeedUpSecondsWhenFeeding(24000)` = 120s ->
/// `ageUp` keeps the age negative (`AgeableMob.ageUp:116-126`) — the pig
/// is still a baby when `playEatingSound` runs (probe shape 3:
/// `entity.baby_pig.eat` pitch 1.4538).
/// SMOLMC STATUS (classification: MISSING, not a mask): `mob_interact`
/// (`replication/mobs/husbandry.rs:158-217`) implements ONLY bucket+cow
/// (milk), shears+sheep and dye+sheep — there is NO food branch, so a
/// carrot on a pig exits at the coat guard — `let Some(coat) = &mob.coat
/// else { return false }` (`husbandry.rs:188-189`; a pig's `coat` is
/// `None`: `mobs.rs:442` `(kind == MobKind::Sheep).then(...)`) — with no
/// sound. (`:197-202` are the SHEEP dye-validity guards, unreachable for
/// a pig.) The interact packet itself is accepted end-to-end (inbound
/// stub `lib.rs:3146-3152` -> decode `protocol-777/src/pvp.rs:203-213` ->
/// dispatch `replication/combat.rs:4440-4452`), the carrot fixture works
/// (`set_hotbar_slots` -> `fixture_inventory`), and pigs are summonable —
/// so the twin fails on the eat-existence rows themselves
/// (ENT-edge_sounds-05).
/// LIMITS: position tolerance 2.0 blocks (NoAI keeps the pigs stationary;
/// a NoAI-ignoring backend drifts — see LIMITS in the module doc); the
/// adult oracle is the SAME synched-index oracle as T2 (absent index =>
/// classic), so no `/data merge` forcing is needed and no selector mask
/// applies to the adult row on SmolMC.
async fn scenario_pig_eat_sound_matches_the_variant_set(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mut failures: Vec<String> = Vec::new();

    // Carrot in the main hand (a PIG_FOOD member).
    b.set_hotbar_slots(&c, OP, &[(0, "carrot", 1)]).await;

    // --- Adult: oracle-driven expected id (same pattern as T2). ---
    let mark0 = c.mark();
    let adult = summon(b, &c, "pig", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    b.quiet().await;
    let variant = variant_from_events(&c, &c.events_since(mark0), "pig", adult.id);
    let expect = match variant.as_str() {
        "mini" => "entity.pig_mini.eat",
        "big" => "entity.pig_big.eat",
        _ => "entity.pig.eat",
    };

    let m1 = c.mark();
    c.send_all(vec![
        out::interact(adult.id, 0, [2.5, 64.0, 2.5], false),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(3).await;
    b.quiet().await;
    let ev1 = c.events_since(m1);
    let hits1 = sound_hits(&ev1);
    let eats = hits_named(&hits1, &[expect]);
    if eats.len() != 1 {
        failures.push(format!(
            "adult (drawn variant '{variant}'): expected exactly 1 '{expect}', got \
             {}:\n{}",
            eats.len(),
            fmt_events(&ev1)
        ));
    } else {
        let h = eats[0];
        if h.source != SRC_NEUTRAL {
            failures.push(format!("adult eat source {} != 6 (NEUTRAL)", h.source));
        }
        if h.volume != 1.0 {
            failures.push(format!("adult eat volume {} != 1.0", h.volume));
        }
        if !voice_pitch_ok(h.pitch) {
            failures.push(format!(
                "adult eat pitch {} outside the adult getVoicePitch range (0.8, 1.2)",
                h.pitch
            ));
        }
        if let Some(p) = h.pos {
            let d = pos_disp(p, [2.5, 64.0, 2.5]);
            if d > 2.0 {
                failures.push(format!(
                    "adult eat position {p:?} is {d:.3} blocks from the pig (tolerance 2.0)"
                ));
            }
        }
    }
    // Negative: NO other eat id (other variants OR the baby set) may appear
    // in the adult window — a backend mixing sets would leak here.
    let leaked: Vec<String> = hits_named(&hits1, sound_ids("pig", "eat"))
        .iter()
        .filter(|h| h.name != expect)
        .map(|h| h.name.clone())
        .collect();
    if !leaked.is_empty() {
        failures.push(format!(
            "non-drawn eat ids leaked into the adult window: {leaked:?}"
        ));
    }

    // --- Baby: {Age:-24000} (see module note: AgeLocked babies cannot
    // eat; a plain Age:-1 races the one-tick growth). ---
    let m2 = c.mark();
    let baby = summon(b, &c, "pig", [2.5, 64.0, -2.5], "{NoAI:1b,Age:-24000}").await;
    b.quiet().await;
    // Positive evidence the baby precondition BEFORE the baby eat row: the
    // synched baby flag (index 16) must pair true. A backend with no age
    // model pairs nothing — that is recorded as a precondition failure
    // (mask class), not silently skipped.
    let baby_pair = pairing_data(&c.events_since(m2), baby.id);
    let baby_flag = baby_pair
        .as_ref()
        .and_then(|rows| rows.iter().find(|(i, _)| *i == 16).map(|(_, v)| v.clone()));
    match baby_flag {
        Some(MetaValue::Bool(true)) => {}
        other => failures.push(format!(
            "baby precondition: expected the synched baby flag (index 16) = true, got \
             {other:?} — without it the baby eat row below is uninterpretable (backend \
             without an age model: pairing was {baby_pair:?})"
        )),
    }

    let m3 = c.mark();
    c.send_all(vec![
        out::interact(baby.id, 0, [2.5, 64.0, -2.5], false),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(3).await;
    b.quiet().await;
    let ev3 = c.events_since(m3);
    let hits3 = sound_hits(&ev3);
    let beats = hits_named(&hits3, &["entity.baby_pig.eat"]);
    if beats.len() != 1 {
        failures.push(format!(
            "baby: expected exactly 1 'entity.baby_pig.eat', got {}:\n{}",
            beats.len(),
            fmt_events(&ev3)
        ));
    } else {
        let h = beats[0];
        if h.source != SRC_NEUTRAL {
            failures.push(format!("baby eat source {} != 6 (NEUTRAL)", h.source));
        }
        if h.volume != 1.0 {
            failures.push(format!("baby eat volume {} != 1.0", h.volume));
        }
        if !baby_voice_pitch_ok(h.pitch) {
            failures.push(format!(
                "baby eat pitch {} outside the baby getVoicePitch range (1.3, 1.7)",
                h.pitch
            ));
        }
    }
    // Negative: no adult eat id may appear in the baby window.
    let adult_ids: Vec<&str> = sound_ids("pig", "eat")
        .iter()
        .copied()
        .filter(|n| !n.starts_with("entity.baby_pig"))
        .collect();
    let leaked3: Vec<String> = hits_named(&hits3, &adult_ids)
        .iter()
        .map(|h| h.name.clone())
        .collect();
    if !leaked3.is_empty() {
        failures.push(format!(
            "adult eat ids leaked into the baby window: {leaked3:?}"
        ));
    }

    assert!(
        failures.is_empty(),
        "pig eat rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

dual! {
    ambient_ids_match_the_species_variant_registry_and_the_creeper_has_none => scenario_ambient_variant_membership();
    hurt_sound_ids_match_the_species_variant_registry => scenario_hurt_membership();
    death_sound_ids_match_the_species_variant_registry => scenario_death_membership();
    zombie_step_sound_rides_the_chase_at_volume_015_pitch_1 => scenario_zombie_step_while_chasing();
    pig_eat_sound_matches_the_variant_set => scenario_pig_eat_sound_matches_the_variant_set();
}
