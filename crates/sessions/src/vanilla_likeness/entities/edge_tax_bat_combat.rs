//! `edge_tax_bat` COMBAT laws — the punch-wake ordering (B4, probe-gated
//! probe-teoz5b2a) with the hurt-sound law, and the sword-kill
//! no-drops/no-orbs law (B7) with the death-sound + hurt-exclusion law.
//! Every row is a stock-only witness under the uniform ENT-edge_bat-01
//! mask (`edge_tax_bat_support::require_bat_surface`). Status: AWAITING
//! VALIDATION.
//!
//! # Exclusion (mechanism wording)
//!
//! - **B8 fall immunity**: `Bat.checkFallDamage` is EMPTY (`Bat.java:189-
//!   190`) — the law is traced but has NO reachable deterministic
//!   witness: an awake bat's flight steering (`Bat.java:157-176` — target
//!   y ∈ [y−2, y+3], vertical steering toward ±0.7, ×0.6 damping on the
//!   awake tick `:124`) makes sustained descent RNG-bound (stock trace:
//!   −0.9 blocks over 60 ticks, net drift UP); a NoAI bat has NO gravity
//!   (the travel step — incl. gravity — is gated by `isEffectiveAi`,
//!   `LivingEntity.java:3317`); a resting bat is y-locked (`Bat.java:120-
//!   122`). No wire-observable fall vector exists for a bat → excluded
//!   with the mechanism (anti-deferral: traced + unreachable).
//!
//! Wire-index inventory, D-ledger (B-D1/B-D2/B-D3) and the other exclusion
//! mechanism wording live in `edge_tax_bat_support.rs`.

use super::edge_ai_goals2_support::level_events_full;
use super::edge_breed_support::{damage_type_id, set_difficulty};
use super::edge_drops_support::{added, place};
use super::edge_phys_support::{GROUND, gamerule, removed_at, setblock};
use super::edge_tax_bat_support::*;
use super::edge_tax_cubes_support::{sound_full, sword_kill_until_gone};
use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};

/// VANILLA: the punch-wake ordering (B4). The attack packet is processed
/// BEFORE the bat's first entity tick (probe-teoz5b2a, stock green):
/// `hurtServer` (`Bat.java:197-208`) runs its invuln gate, wakes the
/// resting bat (`setResting(false)` — NO 1025 there) and calls super; the
/// bat's first tick then sees an AWAKE bat → the flight branch
/// (`Bat.java:156-180`), so the wake branch (`Bat.java:150-155`, the only
/// 1025 emitter outside the proximity/punch paths) NEVER runs. A second
/// punch inside the 20-tick hurt cooldown (`LivingEntity.java:1293-1296`,
/// the `sword_kill_until_gone` hit-rate law) produces ZERO further
/// DamageEvents. Health law: the 1.0 bare-hand punch on the 6.0-max bat
/// (`Bat.java:98-100` — createAttributes adds MAX_HEALTH on the Mob attrs,
/// NO ATTACK_DAMAGE override) → the first post-hit sync is 5.0.
/// Precondition discipline: difficulty normal + `natural_health_regeneration
/// false` (the health-delta scenes — no regen drift; trap list).
/// PATH: ceiling stone [10,65,10] (no unconditional wake), `{BatFlags:1b}`
/// bat at [10.5,64,10.5], player [8.5,64,8.5] (distance 2.83 — inside BOTH
/// the reach and the 4.0 proximity); the attack goes out IMMEDIATELY after
/// the summon success; window 2 ticks per punch.
/// EXPECT: exactly ONE DamageEvent (source_type = player_attack, cause =
///   direct = the player id); ZERO 1025 window-wide; idx-16 == [1,1,0]
///   (transition at T+1 — B-D3); idx-9 shows 6.0 → 5.0; the NON-LETHAL hit
///   plays `entity.bat.hurt` (`LivingEntity.java:1340-1341` `playHurtSound`
///   — the tookFullDamage branch; `Bat.java:77-80` → BAT_HURT) with the
///   voice pitch = `getVoicePitch()` × 0.95 (`Bat.java:67-70`) over the
///   adult band (0.8, 1.2) → [0.76, 1.14] (`LivingEntity.java:2457-2459`);
///   the second punch adds ZERO DamageEvents.
/// WHY: the ordering is the whole law — packet-first makes the hurt-wake
///   observable WITHOUT a 1025; the invuln negative pins the cooldown gate.
/// DETECTS: an entity-tick-first packet order (a 1025 would appear), a
///   hurtServer that skips the wake, a missing invuln gate, a wrong punch
///   damage, a missing/mis-pitched hurt sound, a wrong index.
/// LIMITS: the second punch's landing is positional (the bat drifts < ~0.2
///   blocks within 2 ticks of the wake — the reach is 3.0); the 1025
///   absence is the positive law, not a silent timeout (the first punch's
///   DamageEvent proves the hit channel works).
async fn sc_bat_punch_wake(b: &Backend) {
    require_bat_surface(b, "punch-wake");
    let c = rig(b, "BatCombatA", [8.5, GROUND, 8.5]).await;
    set_difficulty(b, &c, "normal", 2).await;
    gamerule(b, &c, "natural_health_regeneration", "false").await;
    setblock(b, &c, [10, 65, 10], "stone").await;
    steps(b, 2).await; // the admin replies must not race into the window
    let me = c.entity();
    let patk = damage_type_id(&c, "minecraft:player_attack");
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    // The attack goes out IMMEDIATELY — before any step: the packet must
    // be processed before the bat's first entity tick for the hurt-wake
    // law (probe-teoz5b2a).
    c.send(out::attack(id));
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let dmg = bat_damage_rows(&ev, id);
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: the punch lands exactly one DamageEvent (packet-first \
         order — probe-teoz5b2a):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (dmg[0].1, dmg[0].2, dmg[0].3),
        (patk, me, me),
        "vanilla: the punch is attributed to the player (player_attack \
         source, cause = direct = player id {me}):\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LIFTOFF).is_empty(),
        "vanilla: hurtServer wakes the bat (Bat.java:197-208) BEFORE the \
         wake branch can run → ZERO 1025:\n{}",
        fmt_events(&ev)
    );
    let r = bat_flags_rows(&ev, id);
    assert_eq!(
        r.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1), MetaValue::Byte(0)],
        "vanilla: idx-16 [1,1,0] — pairing + dirty resend at T, the \
         hurt-wake transition at T+1 (B-D3):\n{}",
        fmt_events(&ev)
    );
    let h = bat_health_rows(&ev, id);
    assert!(
        h.iter().any(|(_, v)| *v == 5.0) && h.iter().all(|(_, v)| *v == 6.0 || *v == 5.0),
        "vanilla: idx-9 shows 6.0 → 5.0 (the 1.0 punch on the 6.0-max bat \
         — Bat.java:98-100, no ATTACK_DAMAGE override), got {h:?}:\n{}",
        fmt_events(&ev)
    );
    // The hurt-sound law: the NON-LETHAL hit plays entity.bat.hurt
    // (LivingEntity.java:1340-1341 playHurtSound — the tookFullDamage
    // branch; Bat.java:77-80 → BAT_HURT) with the voice pitch =
    // getVoicePitch() × 0.95 over the adult band (0.8, 1.2) → [0.76, 1.14].
    let hs = sound_full(&ev, "entity.bat.hurt");
    assert!(
        !hs.is_empty(),
        "vanilla: the non-lethal punch plays entity.bat.hurt \
         (LivingEntity.java:1340-1341):\n{}",
        fmt_events(&ev)
    );
    assert!(
        hs.iter()
            .all(|(_, _, pitch, _)| (0.76..=1.14).contains(pitch)),
        "vanilla: the hurt pitch = getVoicePitch() × 0.95 over the adult \
         band (0.8, 1.2) (Bat.java:67-70 — LivingEntity.java:2457-2459) → \
         [0.76, 1.14], got {hs:?}:\n{}",
        fmt_events(&ev)
    );
    // The invuln negative: a second punch inside the 20-tick hurt cooldown
    // (LivingEntity.java:1293-1296) adds ZERO DamageEvents.
    let m2 = c.mark();
    c.send(out::attack(id));
    steps(b, 2).await;
    b.quiet().await;
    let ev2 = c.events_since(m2);
    let dmg2 = bat_damage_rows(&ev2, id);
    assert!(
        dmg2.is_empty(),
        "vanilla: the second punch is inside the 20-tick hurt cooldown \
         (LivingEntity.java:1293-1296) → ZERO further DamageEvents, got \
         {dmg2:?}:\n{}",
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

/// VANILLA: the sword-kill no-drops/no-orbs law (B7). A diamond sword (7)
/// ≥ the 6.0-max bat → the FIRST landed hit kills (`sword_kill_until_gone`
/// 8-tick cadence vs the 20-tick hurt cooldown). The kill laws:
///   (a) ZERO experience orbs — the bat's `xpReward` is 0 (`Mob.java:129`
///       default; NO override in Bat/AmbientCreature), so
///       `getBaseExperienceReward` (`Mob.java:346-367` — the `xpReward > 0`
///       branch does not run, it returns `this.xpReward` = 0) →
///       `getExperienceReward` (`LivingEntity.java:612-615`) =
///       `processMobExperience(..., 0)`; the memory gate
///       (`LivingEntity.java:1664` — `lastHurtByPlayerMemoryTime > 0` set
///       to 100 by `resolvePlayerResponsibleForDamage :1484` ∧
///       `shouldDropExperience` ∧ MOB_DROPS) MAY pass, but `award(0)`
///       spawns NOTHING (`ExperienceOrb.java:210-218` `while(amount>0)` —
///       deterministic zero, no RNG);
///   (b) ZERO item entities — `data/<ns>/loot_table/entities/bat.json` is
///       the entity table with ZERO pools;
///   (c) the DEATH sound plays with the bat voice pitch, and the HURT
///       sound is EXCLUDED: `LivingEntity.hurt:1330-1342` — the
///       `isDeadOrDying` branch plays ONLY `makeSound(getDeathSound())`
///       (`Bat.java:82-85` → BAT_DEATH); `playHurtSound` (:1340-1341)
///       runs ONLY on the non-lethal `tookFullDamage` branch. Pitch =
///       `getVoicePitch()` × 0.95 (`Bat.java:67-70`) over the adult band
///       (0.8, 1.2) (`LivingEntity.java:2457-2459`) → (0.76, 1.14) OPEN.
/// Precondition discipline: the sword is given BEFORE the mark (the
///   give-item noise exclusion — trap (j)); the player is named explicitly
///   (trap (k)); NoAI + `BatFlags:1b` pins the bat (no gravity — trap (h):
///   NoAI skips the travel/gravity step, `LivingEntity.java:3317`).
/// PATH: op player "BatKillOp" + clear + give diamond_sword + place at
///   [9.0,64,8.5]; `{NoAI:1b,BatFlags:1b,PersistenceRequired:1b}` bat at
///   [10.5,64,10.5] (distance ~2.5 — inside the reach); sword-kill loop;
///   window = kill + 10 ticks.
/// EXPECT: `removed_at` present (the positive control that the kill
///   happened — the zeros below are only meaningful with it); exactly ONE
///   DamageEvent (player_attack, cause = direct = player); ZERO
///   experience_orb AddEntities; ZERO item AddEntities; ≥1 entity.bat.death
///   with every pitch within [0.76, 1.14]; ZERO entity.bat.hurt (the
///   lethality exclusivity — :1330-1342).
/// WHY: the bat is the zero-XP/zero-loot contrast against the cube family's
///   {3,1,1} orb scene — the `xpReward = 0` law and the empty loot table
///   are both deterministic (no RNG in the zero path); the sound
///   exclusivity is the :1330-1342 branch law (a lethal hit plays the
///   death sound ONLY — stock trace: sound 148 = entity.bat.death, hurt
///   149 absent).
/// DETECTS: a nonzero bat xpReward, a loot-table regression, a missing
///   death sound, a hurt sound that leaks onto the lethal hit, a pitch
///   outside the ×0.95 band, a wrong damage attribution.
/// LIMITS: the orb channel's positivity is NOT re-proven here (the cube
///   XP scene carries it); the sound attribution is by NAME (bat-specific
///   names — no position ambiguity; trap (d) scene isolation); orb PICKUP
///   cannot mask a zero (there are no orbs to pick up).
async fn sc_bat_sword_kill_no_drops(b: &Backend) {
    require_bat_surface(b, "sword-kill no-drops");
    let c = rig(b, "BatKillOp", [8.5, GROUND, 8.5]).await;
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    s.clear("BatKillOp").await;
    // The give noise lands BEFORE the mark (trap (j)).
    s.give("BatKillOp", "diamond_sword", 1).await;
    place(b, &c, "BatKillOp", [9.0, GROUND, 8.5]).await;
    let me = c.entity();
    let patk = damage_type_id(&c, "minecraft:player_attack");
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let item_kind = crate::vanilla_likeness::vanilla::entity_type("item");
    let m = c.mark();
    let id = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{NoAI:1b,BatFlags:1b,PersistenceRequired:1b}",
    )
    .await
    .1;
    assert!(
        sword_kill_until_gone(b, &c, id).await,
        "PRECONDITION: the 6.0-max bat #{id} must die to the diamond sword \
         (7 ≥ 6 — one landed hit)"
    );
    steps(b, 10).await;
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        removed_at(&ev, id).is_some(),
        "vanilla: the killed bat is removed (the positive control for the \
         zero laws below):\n{}",
        fmt_events(&ev)
    );
    let dmg = bat_damage_rows(&ev, id);
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: the killing blow is exactly one DamageEvent:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (dmg[0].1, dmg[0].2, dmg[0].3),
        (patk, me, me),
        "vanilla: the killing blow is attributed to the player:\n{}",
        fmt_events(&ev)
    );
    let orbs = added(&ev, orb_kind);
    assert!(
        orbs.is_empty(),
        "vanilla: the bat carries xpReward = 0 (Mob.java:129 — no override) \
         → award(0) spawns ZERO orbs (ExperienceOrb.java:210-218 \
         while(amount>0)), got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let items = added(&ev, item_kind);
    assert!(
        items.is_empty(),
        "vanilla: bat.json is the entity table with ZERO pools → ZERO item \
         drops, got {}:\n{}",
        items.len(),
        fmt_events(&ev)
    );
    // The sound law (:1330-1342 — the hurt/death EXCLUSIVITY): the
    // LETHAL hit plays entity.bat.death ONLY (the isDeadOrDying branch);
    // entity.bat.hurt (149) NEVER accompanies a lethal hit.
    let ds = sound_full(&ev, "entity.bat.death");
    assert!(
        !ds.is_empty(),
        "vanilla: the killing blow plays entity.bat.death \
         (LivingEntity.java:1330-1336 — the isDeadOrDying branch;\
         Bat.java:82-85):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ds.iter()
            .all(|(_, _, pitch, _)| (0.76..=1.14).contains(pitch)),
        "vanilla: the death pitch = getVoicePitch() × 0.95 over the adult \
         band (0.8, 1.2) (Bat.java:67-70 — LivingEntity.java:2457-2459) → \
         [0.76, 1.14], got {ds:?}:\n{}",
        fmt_events(&ev)
    );
    let hs = sound_full(&ev, "entity.bat.hurt");
    assert!(
        hs.is_empty(),
        "vanilla: the lethal hit EXCLUDES the hurt sound \
         (LivingEntity.java:1330-1342 — playHurtSound runs ONLY on the \
         non-lethal tookFullDamage branch), got {hs:?}:\n{}",
        fmt_events(&ev)
    );
}

dual! {
    bat_combat_punch_wake / stock_bat_combat_punch_wake => sc_bat_punch_wake();
    bat_combat_sword_kill_no_drops / stock_bat_combat_sword_kill_no_drops => sc_bat_sword_kill_no_drops();
}
