//! `edge_tax_phgh` COMBAT laws — the ghast fireball impact/explosion rows
//! (C1), the reflected-kill chain (C2, probe P5-gated), the phantom burn
//! repair row (C3, probe P3-gated — carries the contract of the broken
//! `mobs_deep.rs::phantom_burns_in_daylight`, which stays untouched), the
//! swoop-strike law (C4), its creative negative (C5) and the cat-fear
//! interaction (C6). Every row is a stock-only witness under the uniform
//! ENT-edge_phantom_ghast-01 mask. Status: AWAITING VALIDATION.
//!
//! Wire-index inventory, cadence arithmetic and exclusion mechanism wording
//! live in `edge_tax_phgh_support.rs`; probe lineage:
//! `edge_tax_phgh_probe.rs` (P3/P5).

use super::edge_ai_goals2_support::level_events_full;
use super::edge_breed_support::{damage_type_id, effect_to, set_creative, set_difficulty};
use super::edge_drops_support::{added, item_data};
use super::edge_phys_support::{gamerule, removed_at};
use super::edge_tax_cubes_support::sound_full;
use super::edge_tax_equine_support::*;
use super::edge_tax_phgh_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// The ghast target geometry: player at the origin, ghast 10 blocks north at
/// |dy| = 1.5 (the acquisition predicate |dy| ≤ 4 — `Ghast.java:65-67`).
const GH_POS: [f64; 3] = [0.5, 65.5, 10.5];

/// Keeps the ghast inside the target band by console-tpping it home. The
/// server's `@e[type=minecraft:ghast,limit=1]` INTERMITTENTLY misses a LIVING
/// ghast (`argument.entity.notfound.entity`) — a stock/harness trap: the ghast
/// random-walks ±0.15 blk/tick (`RandomFloatAroundGoal` canContinue=false,
/// `Ghast.java:398-404`) and the selector drops it at random (~40% of asserting
/// runs panic on it). On a miss the tp is SKIPPED (the asserting `cmd` would
/// panic and abort a healthy scene); the ghast stays near GH_POS and the
/// behavior under test is unaffected. Fixture only.
async fn keep_ghast(b: &Backend, c: &Client, pos: [f64; 3]) {
    let cmd_str = format!(
        "tp @e[type=minecraft:ghast,limit=1] {} {} {}",
        pos[0], pos[1], pos[2]
    );
    const OK: &str = "commands.teleport.success.location.single";
    const MISS: &str = "argument.entity.notfound.entity";
    let mark = c.mark();
    c.send(out::chat_command(&cmd_str));
    for _ in 0..40 {
        match b {
            Backend::SmolMc(s) => s.settle().await,
            Backend::Stock(s) => s.quiet().await,
        }
        let ev = c.events_since(mark);
        if ev.iter().any(
            |e| matches!(&e.pkt, Cb::SystemChat { text, .. } if text.translate_key() == Some(OK)),
        ) {
            steps(b, 2).await;
            return;
        }
        if ev.iter().any(
            |e| matches!(&e.pkt, Cb::SystemChat { text, .. } if text.translate_key() == Some(MISS)),
        ) {
            steps(b, 2).await; // TOLERATE the miss; continue
            return;
        }
    }
    steps(b, 2).await;
}

/// Aim the player's look angle from `from` (eye) at `to` (target center).
/// MC forward vector: (−sin yaw·cos pitch, −sin pitch, cos yaw·cos pitch) →
/// yaw = atan2(−dx, dz), pitch = −asin(dy/|v|).
fn aim_at(c: &Client, from: [f64; 3], to: [f64; 3]) {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-9);
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = -(dy / len).asin().to_degrees() as f32;
    c.send(out::move_rot(yaw, pitch, true));
}

/// VANILLA: the ghast fireball impacts the player. `LargeFireball`
/// (`hurtingprojectile/LargeFireball.java:47-57`): `onHitEntity` hurts for
/// `6.0F` with `damageSources().fireball(this, owner)`; the impact falls
/// through `Projectile.hitTargetOrDeflectSelf` → `onHit` (`Projectile.java:
/// 303-304`) → `LargeFireball.onHit` (`:33-44`): `explode(..., explosionPower
/// = 1, MOB_GRIEFING, ExplosionInteraction.MOB)` + `discard`. With
/// `mob_griefing` false → the interaction is KEEP (`ServerLevel.java:1288-
/// 1290`) and fire = false → the explosion destroys NOTHING and ignites
/// NOTHING. The blast itself is the vanilla formula
/// (`ExplosionDamageCalculator.getEntityDamageAmount`: `((pow²+pow)/2)·7·2r
/// + 1`, pow = (1−dist/2r)·exposure — `ExplosionDamageCalculator.java:30-
/// 36`): point-blank r=1.0 → 10-15 damage — a 20 HP player would die, so
/// the fixture raises `max_health` to 40 and heals (attribute command:
/// `commands.attribute.base_value.set.success` — `AttributeCommand.java:
/// 149-155`). The fireball's flight: spawned 4 blocks ahead of the ghast's
/// eye band aimed at the target's `getY(0.5)` (`Ghast.java:483-496`), speed
/// 0.1/tick (`AbstractHurtingProjectile.INITAL_ACCELERATION_POWER`) — the
/// 6-block remainder crosses in ≤ 100 ticks.
/// PATH: frozen stock → `gamerule mob_griefing false` + `attribute HitOp
/// minecraft:max_health base set 40` + instant_health → ghast at GH_POS
/// (keep-alive) → loop until the fireball AddEntity → tp the ghast 200
/// blocks away (no second fireball in-window; the in-flight fireball keeps
/// its straight trajectory — the owner stays alive so it is NOT discarded,
/// `AbstractHurtingProjectile.tick :72-75`) → 100-tick window for the
/// impact.
/// EXPECT: ≥1 DamageEvent on the player with source_type == the synced
/// `minecraft:fireball` registry id and direct == the fireball entity id;
/// ≥1 Cb::Explode with radius 1.0 and blocks >= 1 (the blast ran); the
/// player's MIN health over the window is < 34.0 = 40 − 6.0 (the exact
/// threshold proving the impact landed; regen-resistant — regen only raises).
/// WHY: the 6.0F is the un-scaled constant; the radius 1.0 is the default
/// `explosionPower` (`Ghast.java:49-50`). The mob_griefing-false KEEP law
/// (`ServerLevel.java:1288-1290`) is source-traced — `ServerExplosion.explode`
/// returns `toBlow.size()` regardless of interaction (:269-287), so the packet
/// count proves only that the blast ran, not the interaction mode.
/// DETECTS: a wrong impact damage, a missing explosion, a wrong fireball
/// owner, a missed impact, a griefing leak that changes the radius.
/// LIMITS: the blast's own contribution is NOT asserted exactly (the
/// exposure RNG brackets it — the band carries 10-15 + margin); the
/// deflected variant is owned by C2.
async fn sc_phgh_ghast_fireball_player_hit(b: &Backend) {
    require_phgh_surface(b, "ghast fireball player hit");
    let c = rig(b, "HitOp", [0.5, 64.0, 0.5]).await;
    gamerule(b, &c, "mob_griefing", "false").await;
    // Pin NORMAL: Player.hurtServer :689-700 scales scalesWithDifficulty
    // damage on EASY (min(d/2+1, d)) / HARD (×1.5) — NORMAL is the identity,
    // so the 6.0F impact and the blast stay at their un-scaled constants.
    set_difficulty(b, &c, "normal", 2).await;
    // Drain the difficulty SystemChat reply before the next command window
    // (the trio D-law: settle after every switch; matches the swoop row).
    steps(b, 2).await;
    cmd(
        b,
        &c,
        "attribute HitOp minecraft:max_health base set 40",
        "commands.attribute.base_value.set.success",
    )
    .await;
    effect_to(b, &c, "HitOp", "instant_health", 255, 10).await;
    steps(b, 2).await;
    let m = c.mark();
    let (_, _gid, _, _) =
        summon_wait_trim(b, &c, "ghast", GH_POS, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    let mut fb_id = None;
    for _ in 0..20 {
        steps(b, 10).await;
        keep_ghast(b, &c, GH_POS).await;
        let ev = c.events_since(m);
        if let Some((_, id, _, _)) = added(&ev, fb_kind).first() {
            fb_id = Some(*id);
            break;
        }
    }
    let fb_id = fb_id.expect("PRECONDITION the ghast fires within the window");
    // One fireball only: move the ghast 200 blocks away (the in-flight
    // fireball keeps its straight trajectory — the owner stays alive, so it
    // is NOT discarded; AbstractHurtingProjectile.tick :72-75).
    cmd(
        b,
        &c,
        "tp @e[type=minecraft:ghast,limit=1] 0.5 65.5 200.5",
        "commands.teleport.success.location.single",
    )
    .await;
    steps(b, 100).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let player = c.st().entity;
    let fireball_dt = damage_type_id(&c, "minecraft:fireball");
    let hits: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                direct,
                ..
            } if *id == player && *source_type == fireball_dt => Some(*direct),
            _ => None,
        })
        .collect();
    assert!(
        !hits.is_empty() && hits.iter().all(|d| *d == fb_id),
        "vanilla: the fireball hurts the player for the fireball damage \
         type with itself as the direct entity (LargeFireball.onHitEntity \
         6.0F — :47-57): got {hits:?} (fireball #{fb_id}):\n{}",
        fmt_events(&ev)
    );
    let booms: Vec<f32> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Explode { radius, blocks, .. } => Some((*radius, *blocks)),
            _ => None,
        })
        .map(|(r, bl)| {
            // `ServerExplosion.explode()` returns `toBlow.size()` — the count
            // of sampled positions — REGARDLESS of the interaction (:269-287;
            // `interactsWithBlocks()` :306 gates destruction, not the count).
            // The KEEP law itself (mob_griefing false → ExplosionInteraction.MOB
            // → ServerLevel.java:1288-1290) is source-traced; the packet can
            // only prove the explosion RAN at radius 1.0.
            assert!(
                bl >= 1,
                "vanilla: the explosion's position count is >= 1 (the \
                 blast ran — ServerExplosion.explode :269-287):\n{}",
                fmt_events(&ev)
            );
            r
        })
        .collect();
    assert!(
        !booms.is_empty() && booms.iter().all(|r| *r == 1.0),
        "vanilla: the fireball explodes at its default explosionPower 1 \
         (Ghast.java:49-50 + LargeFireball.java:40): {booms:?}\n{}",
        fmt_events(&ev)
    );
    let h = health_rows(&ev, player);
    // Regen-resistant: natural regen only raises health, so the MIN over the
    // window captures the impact floor. 34.0 = 40 − 6.0 is the exact
    // threshold proving the fireball's 6.0F impact landed. The blast's own
    // contribution is NOT asserted: when it is < 6.0 it is swallowed by the
    // fireball's damage cooldown (`LivingEntity.hurtServer` rejects
    // `damage <= lastHurt` while the cooldown runs), so min stays at 34.0;
    // when larger it only lowers min further. Either way min ≤ 34.0.
    let min_h = h.iter().map(|(_, v)| *v).fold(f32::MAX, f32::min);
    assert!(
        min_h > 0.0 && min_h <= 34.0,
        "vanilla: the impact drops the player by ≥ 6.0 (the fireball \
         constant, LargeFireball.java:47-57; NORMAL is the identity on \
         scalesWithDifficulty) — min health 40 → {min_h}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the reflected-kill chain (probe P5-gated). The player's attack
/// on a `#redirectable_projectile` deflects it (`Player.java:994-1003` →
/// `ProjectileDeflection.AIM_DEFLECT` — velocity = lookAngle × 1.0,
/// `ProjectileDeflection.java:24-31`) and flips the owner to the player
/// (`Projectile.java:312-319`). The deflected fireball hits the ghast:
/// `LargeFireball.onHitEntity` 6.0 `fireball(fb, player)` →
/// `Ghast.hurtServer` isReflectedFireball → `super.hurtServer(1000.0F)`
/// (`Ghast.java:105-112`) → death (10 max health — `:121`). The loot table
/// (`unz/data/minecraft/loot_table/entities/ghast.json` pool index 2):
/// `all_of[ direct_entity fireball + #is_projectile + killed_by_player ]` →
/// `music_disc_tears` ×1, rolls 1 — the disc IS the mechanism proof that a
/// PLAYER-owned fireball landed the kill (the `killed_by_player` condition
/// credits the fireball's owner, flipped by the deflection).
/// PATH: frozen stock → ghast at GH_POS (keep-alive) → first fireball →
/// punch the fireball EVERY tick while aiming at the ghast's live synced
/// position (the 3.0-range interaction gate makes out-of-range attacks
/// no-ops — `ServerGamePacketListenerImpl.java:2138`) → the ghast dies
/// within 200 punch ticks.
/// EXPECT: the ghast RemoveEntity; one `music_disc_tears` ×1 ItemEntity;
/// the fireball AddEntity rides BEFORE the disc (ordering).
/// WHY: the 1000.0F one-hit law + the disc's condition chain together pin
/// the owner flip (a ghast-owned fireball could never satisfy
/// killed_by_player).
/// DETECTS: a broken deflection, a missing owner flip, a wrong reflected
/// damage, a lost disc condition.
/// LIMITS: the punch-every-tick loop is the empirical deflect window (P5
/// measured it green); the NODAMAGE deflect sound is not asserted (the disc
/// is the stronger mechanism proof). The ghast's 0-1 tear / 0-2 gunpowder
/// pools are RNG — not asserted.
async fn sc_phgh_ghast_reflected_kill(b: &Backend) {
    require_phgh_surface(b, "ghast reflected kill");
    let c = rig(b, "KillOp", [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_, gid, _, _) = summon_wait_trim(b, &c, "ghast", GH_POS, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    let mut fb_id = None;
    for _ in 0..40 {
        steps(b, 10).await;
        keep_ghast(b, &c, GH_POS).await;
        let ev = c.events_since(m);
        if let Some((_, id, _, _)) = added(&ev, fb_kind).first() {
            fb_id = Some(*id);
            break;
        }
    }
    let fb_id = fb_id.expect("PRECONDITION the ghast fires within the window");
    let mut gone = false;
    for _ in 0..200 {
        let (alive, gpos) = {
            let st = c.st();
            (
                st.entities.contains_key(&gid),
                st.entities.get(&gid).map(|e| e.pos),
            )
        };
        if !alive {
            gone = true;
            break;
        }
        if let Some(p) = gpos {
            aim_at(&c, [0.5, 65.32, 0.5], [p[0], p[1] + 2.0, p[2]]);
        }
        c.send(out::attack(fb_id));
        b.tick(1).await;
    }
    assert!(
        gone,
        "vanilla: the deflected fireball kills the ghast in one hit \
         (1000.0F — Ghast.java:105-112) within 200 punch ticks:\n{}",
        fmt_events(&c.events_since(m))
    );
    b.quiet().await;
    b.tick(6).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let removed = removed_at(&ev, gid);
    assert!(
        removed.is_some(),
        "vanilla: the ghast's death rides a RemoveEntities:\n{}",
        fmt_events(&ev)
    );
    let item_kind = vanilla::entity_type("item");
    let disc = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item_kind => Some((e.tick, id)),
            _ => None,
        })
        .find(|(_, id)| {
            item_data(&ev, *id)
                .map(|(n, cnt)| n.ends_with("music_disc_tears") && cnt == 1)
                .unwrap_or(false)
        });
    assert!(
        disc.is_some(),
        "vanilla: the reflected kill drops music_disc_tears ×1 (ghast.json \
         pool 2 — direct fireball + #is_projectile + killed_by_player):\n{}",
        fmt_events(&ev)
    );
    let fb_tick = added(&ev, fb_kind)
        .first()
        .map(|(t, ..)| *t)
        .unwrap_or(u64::MAX);
    assert!(
        fb_tick < disc.map(|d| d.0).unwrap_or(0),
        "vanilla: the fireball precedes its kill's disc (ordering):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the phantom burn repair row (probe P3-gated). `Mob.aiStep`
/// (`Mob.java:508-510`) → `burnUndead` (`:540-554`) → `isSunBurnTick`
/// (`:556-568`): the `monsters_burn` environment attribute (default FALSE —
/// `EnvironmentAttributes.java:65`; the flat world resolves it TRUE at noon
/// via the timeline `day.json:90` keyframes — probe P3 measured the burn)
/// ∧ `br > 0.5` ∧ `rand·30 < (br−0.4)·2` ∧ !water/powder ∧ canSeeSky →
/// `igniteForSeconds(8.0F)`. FLAG_ONFIRE rides Entity idx-0 bit 0
/// (`Entity.java:264-265`); the burn damage is the `minecraft:on_fire` type.
/// This row carries the contract of the BROKEN
/// `mobs_deep.rs::phantom_burns_in_daylight` (its `fixture_mob("phantom")`
/// has no SmolMC surface — the uniform mask); mobs_deep.rs stays untouched
/// (existing test contract).
/// PATH: frozen stock → `time set 6000` → phantom `{PersistenceRequired:1b}`
/// at [2.5, 70.5, 0.5] (open sky, circling altitude) → 200-tick window.
/// EXPECT: ≥1 idx-0 row with bit 0x01 set on the phantom; ≥1 DamageEvent on
/// the phantom with source_type == `minecraft:on_fire`.
/// WHY: the per-tick probability at noon is 1.2/30 = 4% → P(no burn in 200
/// ticks) ≈ 3e-4 — the window is the P3-measured feasible bound.
/// DETECTS: a missing sun-burn path, a wrong flag bit/index, a wrong damage
/// type, a timeline resolution gap (P3 would go red first).
/// LIMITS: the phantom's circling motion is irrelevant (open sky at any
/// altitude); the burn-out (8 s of fire) and the death are NOT bounded.
async fn sc_phgh_phantom_burn_daylight(b: &Backend) {
    require_phgh_surface(b, "phantom burn daylight");
    let c = rig(b, "BurnOp", [0.5, 64.0, 0.5]).await;
    b.time_set(6000).await;
    steps(b, 2).await;
    let m = c.mark();
    let (_, pid, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [2.5, 70.5, 0.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    steps(b, 200).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let flags = flag_rows(&ev, pid);
    assert!(
        flags
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(x) if x & 0x01 != 0)),
        "vanilla: the noon phantom ignites — FLAG_ONFIRE bit 0 rides idx-0 \
         (Entity.java:264-265 + Mob.isSunBurnTick :556-568): got \
         {flags:?}\n{}",
        fmt_events(&ev)
    );
    let onfire = damage_type_id(&c, "minecraft:on_fire");
    let dmg = ev
        .iter()
        .filter(|e| {
            matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. }
                if *id == pid && *source_type == onfire)
        })
        .count();
    assert!(
        dmg >= 1,
        "vanilla: the burning phantom takes minecraft:on_fire damage \
         (igniteForSeconds 8.0 — Mob.java:540-554):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the phantom swoop strike. Target scan: `nextScanTick =
/// reducedTickDelay(20) = 10` (`Phantom.java:511`) → the first scan at
/// entity tick ~10 finds the player (range 64 — `:510`, box
/// inflate(16, 64, 16) — `:520`); the strategy goal starts → `nextSweepTick
/// = adjustedTickDelay(10) = 5` (`:313` + `Goal.java:48-54` — no
/// requiresUpdateEveryTick → reducedTickDelay) → the SWOOP phase at ~tick 15
/// plays `PHANTOM_SWOOP` at volume 10.0, pitch `0.95 + rand·0.1`
/// (`Phantom.java:334`) and anchors 20-40 above the target (`:341-345`);
/// the sweep goal (`:350-430`, MOVE flag) dives toward `moveTargetPoint`
/// (the target's live `getY(0.5)` — `:413-414`) at ~0.13-0.2 blocks/tick
/// (measured) → the dive takes ~55-80 ticks → `bbox.inflate(0.2)
/// .intersects(target.bbox)` → `doHurtTarget` (`:419` →
/// `Mob.java:1494-1497`: ATTACK_DAMAGE = 6 + size — a size-2 phantom hits
/// for 8.0, `mob_attack` type via `createDamageSource` — `LivingEntity.java:
/// 4394-4396`) + `levelEvent(1039, blockPosition, 0)` (`Phantom.java:421`,
/// gated by !isSilent) → CIRCLE.
///
/// FIXTURE LAW — NIGHT: the flat world resolves `monsters_burn` TRUE
/// (probe P3) and world time 0-12000 is DAY (br ≈ 1) → a phantom summoned
/// by day IGNITES (the BURN_IN_DAYLIGHT tag — `Mob.aiStep :508-510` →
/// `burnUndead` → `isSunBurnTick :556-568`) and the fire damage interrupts
/// EVERY dive (`horizontalCollision || wasHurtRecently` → CIRCLE — `:424-
/// 426`; measured gate-3 round 1: the t103 dive aborted at t105 on the t105
/// fire tick). `time set 18000` (midnight, br < 0.5) removes the ignition
/// roll entirely — the scene asserts the strike chain, not the burn.
///
/// PATH: frozen stock → `time set 18000` → phantom
/// `{size:2b, PersistenceRequired:1b}` at [8.5, 70.5, 8.5] (8.5 blocks
/// horizontal — inside every gate) → 220-tick window (strike 1 lands
/// ~t160-185, strike 2 ~t240-295; strike 3 needs ≥ t320 — outside).
/// EXPECT: ≥1 `entity.phantom.swoop` sound at volume 10.0, pitch ∈ [0.95,
/// 1.05), source HOSTILE 5 (`Phantom.java:176-178`); ≥1 DamageEvent on the
/// player with source_type == `minecraft:mob_attack` and direct == the
/// phantom; ≥1 levelEvent 1039 (data 0) within 4 blocks of the player; the
/// player's MIN health over the window is exactly 12.0 (20 − 8.0; one strike
/// lands in-window, regen only raises — NORMAL difficulty is the identity on
/// `scalesWithDifficulty`, `Player.hurtServer :689-700`; EASY measured
/// 8.0 → 5.0 → floor 15.0).
/// WHY: the 6+size ladder, the swoop audio law and the 1039 strike event
/// are one causal chain — the scene pins all three.
/// DETECTS: a wrong strike damage, a missing swoop sound/event, a wrong
/// sound source/volume/pitch band, a broken acquisition, a dive that never
/// converges (the wasHurtRecently interruption trap).
/// LIMITS: natural regen heals upward in-window (measured 12→17), so the
/// law is asserted on the regen-resistant MIN floor (the strike's 12.0); the
/// swoop's dive trajectory is RNG
/// (anchor 20-40 above — excluded, phantom-anchor law); the flight flap is
/// client-only (excluded); the night pin is a fixture (the burn law is
/// owned by the C3 row).
async fn sc_phgh_phantom_swoop_strike(b: &Backend) {
    require_phgh_surface(b, "phantom swoop strike");
    let c = rig(b, "SwoopOp", [0.5, 64.0, 0.5]).await;
    b.time_set(18000).await;
    // Pin NORMAL: Player.hurtServer :689-700 scales scalesWithDifficulty
    // damage (EASY: min(d/2+1, d); HARD: ×1.5) — NORMAL is the identity, so
    // the strike lands at the un-scaled 6+size = 8.0 (measured on EASY:
    // 8.0 → 5.0). Natural regen then heals upward in-window (measured
    // 12→17), so the law is asserted on the regen-resistant MIN floor.
    set_difficulty(b, &c, "normal", 2).await;
    steps(b, 2).await;
    let m = c.mark();
    let (_, pid, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [8.5, 70.5, 8.5],
        "{size:2b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 220).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let swoops = sound_full(&ev, "entity.phantom.swoop");
    assert!(
        !swoops.is_empty(),
        "vanilla: the swoop phase plays entity.phantom.swoop \
         (Phantom.java:334):\n{}",
        fmt_events(&ev)
    );
    for (_, vol, pitch, source) in &swoops {
        assert_eq!(
            *vol,
            10.0,
            "vanilla: the swoop sound's volume is 10.0 (Phantom.java:334):\n{}",
            fmt_events(&ev)
        );
        assert!(
            (0.95..1.05).contains(pitch),
            "vanilla: the swoop pitch is 0.95 + rand·0.1 ∈ [0.95, 1.05) \
             (Phantom.java:334): {pitch}\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            *source,
            PHGH_SRC_HOSTILE,
            "vanilla: the swoop sound rides the HOSTILE source \
             (Phantom.getSoundSource — Phantom.java:176-178):\n{}",
            fmt_events(&ev)
        );
    }
    let mob_attack = damage_type_id(&c, "minecraft:mob_attack");
    let strikes: Vec<i32> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                direct,
                ..
            } if *id == c.st().entity && *source_type == mob_attack => Some(*direct),
            _ => None,
        })
        .collect();
    assert!(
        !strikes.is_empty() && strikes.iter().all(|d| *d == pid),
        "vanilla: the size-2 phantom strikes the player for mob_attack \
         with itself as the direct entity (Mob.doHurtTarget :1494-1497 + \
         createDamageSource :4394-4396): got {strikes:?}:\n{}",
        fmt_events(&ev)
    );
    let bites = level_events_full(&ev, EV_PHANTOM_BITE);
    assert!(
        !bites.is_empty() && bites.iter().all(|b| b.3 == 0 && !b.4),
        "vanilla: the strike rides levelEvent 1039 (data 0, not global — \
         Phantom.java:421 + LevelEvent.java:39):\n{}",
        fmt_events(&ev)
    );
    for b in &bites {
        let d = ((b.2[0] as f64 - 0.5).powi(2)
            + (b.2[1] as f64 - 64.0).powi(2)
            + (b.2[2] as f64 - 0.5).powi(2))
        .sqrt();
        assert!(
            d < 4.0,
            "vanilla: the strike's 1039 position is the phantom's block \
             position at the intersection — within 4 blocks of the player: \
             {d}:\n{}",
            fmt_events(&ev)
        );
    }
    let h = health_rows(&ev, c.st().entity);
    assert!(
        !h.is_empty(),
        "PRECONDITION the strike lands (a health row appears):\n{}",
        fmt_events(&ev)
    );
    // Regen-resistant floor: regen only raises health, so the MIN over the
    // window is the post-strike floor. The player starts at 20.0 (full);
    // the strike (6 + size(2) = 8.0) drops it to 12.0. NORMAL difficulty is
    // the identity on scalesWithDifficulty (Player.hurtServer :689-700;
    // EASY measured 8.0 → 5.0 → floor 15.0). One strike lands in the 220-tick
    // window (strike 2 ~t266+ is outside), so the floor is exactly 12.0.
    let min_h = h.iter().map(|(_, v)| *v).fold(f32::MAX, f32::min);
    assert!(
        (min_h - 12.0).abs() < 0.01,
        "vanilla: the strike deals 6 + size(2) = 8.0 — 20 → 12 (NORMAL is \
         the identity on scalesWithDifficulty, Player.hurtServer :689-700; \
         EASY measured 8.0 → 5.0 → floor 15.0); regen only raises, so min \
         is the strike floor — min {min_h}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the creative negative. The target scan's `canAttack` runs
/// `TargetingConditions.DEFAULT` (= `forCombat()` — `TargetingConditions.java
/// :12/:24-26`) → `targeter.canAttack(target)` → the combat gate rejects an
/// invulnerable player (creative/spectator — `Player.canBeSeenAsEnemy`; the
/// strategy goal's own `player.isCreative()` guard, `Phantom.java:376-381`,
/// covers the same law) → the phantom NEVER acquires a creative target → NO
/// swoop sound, NO 1039, NO damage — ever.
/// PATH: frozen stock → creative player at the origin → phantom
/// `{size:2b, PersistenceRequired:1b}` at [8.5, 70.5, 8.5] → 100-tick
/// window (two full scan cycles — the scan cadence is 10 + 30 ticks,
/// `Phantom.java:511/:519`).
/// EXPECT: zero swoop sounds, zero 1039s, zero DamageEvents on the player.
/// POSITIVE TRIGGER: the phantom's idx-9 health pairs (it exists and ticks).
/// WHY: the negative needs in-scenario positive evidence — the health pair
/// carries it (the D-law pattern).
/// DETECTS: a targeting gate that ignores invulnerability, a wrong index.
/// LIMITS: the scan cadence (10/30) bounds the window; the phantom's
/// circling is irrelevant without a target.
async fn sc_phgh_phantom_swoop_creative_negative(b: &Backend) {
    require_phgh_surface(b, "phantom swoop creative negative");
    let c = rig(b, "NoTargetOp", [0.5, 64.0, 0.5]).await;
    set_creative(b, &c).await;
    // Drain the `gameMode.changed` SystemChat (a SEPARATE reply from the
    // action-bar `run()` waits for) before the mark: it otherwise races into
    // the summon's window and the cmd helper picks it up instead of
    // `commands.summon.success` (the trio D-law: settle after every switch).
    steps(b, 2).await;
    let m = c.mark();
    let (_, pid, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [8.5, 70.5, 8.5],
        "{size:2b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 100).await;
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        sound_full(&ev, "entity.phantom.swoop").is_empty(),
        "vanilla: a creative player is never targeted (canAttack — \
         TargetingConditions.DEFAULT; Phantom.java:376-381) — no swoop \
         sound:\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, EV_PHANTOM_BITE).is_empty(),
        "vanilla: a creative player is never targeted — no 1039:\n{}",
        fmt_events(&ev)
    );
    let hits = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == c.st().entity))
        .count();
    assert_eq!(
        hits,
        0,
        "vanilla: a creative player is never targeted — no damage:\n{}",
        fmt_events(&ev)
    );
    let h = health_rows(&ev, pid);
    assert!(
        !h.is_empty(),
        "vanilla: the positive trigger — the phantom exists and ticks \
         (idx-9 pairs):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the cat-fear interaction. The cat scan lives in
/// `PhantomSweepAttackGoal.canContinueToUse()` (`Phantom.java:368-402`) — it
/// runs ONLY while the sweep goal is RUNNING (the SWOOP phase): when
/// `tickCount > catSearchTick` (every 20+ entity ticks — `:386-389`), all
/// `Cat`s within the phantom's bbox inflated 16.0 (STILL_ALIVE — `:389`) get
/// `cat.hiss()` (`:395` → `Cat.java:270-272`: the sound variant's hissSound
/// — the CLASSIC default, `Cat.java:205-212`; the NBT summon's
/// `finalize = false` SKIPS the randomizing `finalizeSpawn` `:410-415`, so
/// the define-time default CLASSIC is deterministic) → `isScaredOfCat =
/// true` (`:398`) → `canContinueToUse` returns false (`:401`) → `stop()`
/// clears the target + phase → CIRCLE (`:405-409`) → the dive aborts BEFORE
/// the intersection → NO strike. The swoop SOUND necessarily PRECEDES the
/// hiss (the scan needs the SWOOP phase the sound announces — measured
/// gate-3 round 1: swoop t104, hiss t108). The hiss wire law: `makeSound`
/// → position-based `Cb::Sound` (NO entity id — attribution is the cat's
/// position), volume 1.0 (`LivingEntity.getSoundVolume :2453-2455`), pitch
/// (rand−rand)·0.2 + 1.0 ∈ (0.8, 1.2) (adult `getVoicePitch`), source
/// NEUTRAL 6 (no Cat override of `getSoundSource`).
/// FIXTURE LAW — NIGHT: same as the swoop row (`monsters_burn` TRUE on the
/// flat world + day-time br → ignition → wasHurtRecently dive abort); the
/// midnight pin keeps the scene clean (the suppression law is the scan +
/// canContinueToUse, not the burn).
/// PATH: frozen stock → `time set 18000` → cat `{PersistenceRequired:1b}`
/// at [6.5, 64.0, 6.5] + phantom `{size:2b, PersistenceRequired:1b}` at
/// [8.5, 70.5, 8.5] (3.7 blocks apart — inside the 16-box) → 80-tick window
/// (the scan runs on the first sweep-phase evaluation ~t105-108; the strike
/// needs ~t160+ — outside; the swoop SOUND is in-window).
/// EXPECT: ≥1 `entity.cat.hiss` Cb::Sound at volume 1.0, pitch ∈ (0.8, 1.2),
/// source 6, position within 5.0 of the cat's summon point (the wire pos is
/// fixed-point ×8 — `ClientboundSoundPacket.java:27-29`); ≥1 swoop sound
/// (the enabling sweep); ZERO 1039s; ZERO DamageEvents on the player.
/// WHY: the fear suppression is the law — a scared phantom's dive aborts
/// before intersection; the hiss's exact wire shape pins the sound-variant
/// determinism.
/// DETECTS: a missing cat scan, a wrong hiss volume/source/pitch, a fear
/// flag that fails to suppress the strike, a randomized sound variant
/// leaking through the summon, a scan that fires outside the SWOOP phase.
/// LIMITS: the hiss count is ≥1 (the scan runs once per dive; the goal stops
/// after the first scan — a re-scan needs a re-dive); the cat's own AI
/// (sitting/strolling) is irrelevant inside the 16-box (the position band
/// covers the stroll); the swoop count is ≥1 (the strategy goal keeps
/// ticking after the fear stop — the second sweep ~t184+ is outside the
/// window).
async fn sc_phgh_phantom_cat_fear(b: &Backend) {
    require_phgh_surface(b, "phantom cat fear");
    let c = rig(b, "CatOp", [0.5, 64.0, 0.5]).await;
    b.time_set(18000).await;
    steps(b, 2).await;
    let m = c.mark();
    let (_, _, _, _) =
        summon_wait_trim(b, &c, "cat", [6.5, 64.0, 6.5], "{PersistenceRequired:1b}").await;
    let (_, pid, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [8.5, 70.5, 8.5],
        "{size:2b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 80).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let want = vanilla::sound("entity.cat.hiss");
    let full = "minecraft:entity.cat.hiss";
    let hisses: Vec<(u64, [i32; 3], f32, f32, i32)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                pos,
                volume,
                pitch,
                source,
                ..
            } if *sound == want || inline.as_deref() == Some(full) => {
                Some((e.tick, *pos, *volume, *pitch, *source))
            }
            _ => None,
        })
        .collect();
    assert!(
        !hisses.is_empty(),
        "vanilla: the cat scan hisses — entity.cat.hiss (Phantom.java:386-
         395 + Cat.java:270-272):\n{}",
        fmt_events(&ev)
    );
    for (_, pos, vol, pitch, source) in &hisses {
        // ClientboundSoundPacket.java:27-29 — the wire pos is fixed-point
        // ×8 (LOCATION_ACCURACY 8.0, :14); the harness stores the raw ints,
        // so convert to blocks before measuring (measured [74, 512, 43] →
        // [9.25, 64, 5.375], dist 2.97 from the cat's summon point).
        let d = ((pos[0] as f64 / 8.0 - 6.5).powi(2)
            + (pos[1] as f64 / 8.0 - 64.0).powi(2)
            + (pos[2] as f64 / 8.0 - 6.5).powi(2))
        .sqrt();
        assert!(
            d < 5.0,
            "vanilla: the hiss is position-based at the cat (makeSound — \
             the cat strolls before the ~t105 scan; measured 2.97): dist \
             {d}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            *vol,
            1.0,
            "vanilla: the hiss volume is 1.0 (LivingEntity.getSoundVolume \
             :2453-2455):\n{}",
            fmt_events(&ev)
        );
        assert!(
            (0.8..1.2).contains(pitch),
            "vanilla: the adult hiss pitch is (rand−rand)·0.2 + 1.0 ∈ \
             (0.8, 1.2) (getVoicePitch): {pitch}\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            *source,
            PHGH_SRC_NEUTRAL,
            "vanilla: the hiss rides the NEUTRAL source (no Cat override \
             of getSoundSource):\n{}",
            fmt_events(&ev)
        );
    }
    assert!(
        !sound_full(&ev, "entity.phantom.swoop").is_empty(),
        "vanilla: the scan needs the SWOOP phase — the enabling swoop sound \
         precedes the hiss (Phantom.java:327-337/:368-402):\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, EV_PHANTOM_BITE).is_empty(),
        "vanilla: a scared phantom's dive aborts before intersection — no \
         1039 (isScaredOfCat — Phantom.java:398/:401/:405-409):\n{}",
        fmt_events(&ev)
    );
    let hits = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == c.st().entity))
        .count();
    assert_eq!(
        hits,
        0,
        "vanilla: a scared phantom never strikes — no damage:\n{}",
        fmt_events(&ev)
    );
    let h = health_rows(&ev, pid);
    assert!(
        !h.is_empty(),
        "vanilla: the positive trigger — the phantom exists and ticks:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    phgh_combat_ghast_fireball_player_hit / stock_phgh_combat_ghast_fireball_player_hit => sc_phgh_ghast_fireball_player_hit();
    phgh_combat_ghast_reflected_kill / stock_phgh_combat_ghast_reflected_kill => sc_phgh_ghast_reflected_kill();
    phgh_combat_phantom_burn_daylight / stock_phgh_combat_phantom_burn_daylight => sc_phgh_phantom_burn_daylight();
    phgh_combat_phantom_swoop_strike / stock_phgh_combat_phantom_swoop_strike => sc_phgh_phantom_swoop_strike();
    phgh_combat_phantom_swoop_creative_negative / stock_phgh_combat_phantom_swoop_creative_negative => sc_phgh_phantom_swoop_creative_negative();
    phgh_combat_phantom_cat_fear / stock_phgh_combat_phantom_cat_fear => sc_phgh_phantom_cat_fear();
}
