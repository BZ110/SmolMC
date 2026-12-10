//! Interactions end to end (slice `edge_breed`, wave 2): the sheep wool
//! regrowth chain (EatBlockGoal 1/500 per adult tick -> EntityEvent 10 ->
//! 18-tick eating animation -> grass below turns to dirt with LevelEvent
//! 2001 under `mobGriefing` -> `Sheep.ate()` clears the sheared bit) and the
//! cow milking interaction (bucket on an adult -> milk bucket swap + the
//! COW_MILK sound that the acting player NEVER receives, because
//! `Player.playSound` excludes the actor from the broadcast).
//!
//! Already covered elsewhere and not repeated here: the shearing drops and
//! the wool metadata pairing basics (ai_deep / edge_sync), the baby-cow
//! wheat feed burst (`lifecycle_deep::feeding_baby_cow_wheat_emits_10_
//! happy_villager_particles_and_accelerates_growth` — reused here only as
//! the positive reachability trigger for the baby negative), the 24000-tick
//! natural growth (lifecycle_deep).
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and
//! `unz/data/minecraft/`):
//! - `world/entity/ai/goal/EatBlockGoal.java`: `canUse` 25-33 (per-tick
//!   `nextInt(adjustedTickDelay(isBaby ? 50 : 1000)) != 0` — 1/500 for an
//!   adult; then the block at the mob or the block BELOW must be
//!   `#minecraft:edible_for_sheep`/`GRASS_BLOCK`), `start` 35-40
//!   (`eatAnimationTick = adjustedTickDelay(40)` = 20 —
//!   `Goal.adjustedTickDelay` 48-53 halves unless
//!   `requiresUpdateEveryTick` (29-31, default false); broadcasts EntityEvent
//!   **10**), `tick` 57-80 (decrement; at `adjustedTickDelay(4)` = 2 — i.e.
//!   18 ticks after start — eat: edible block -> destroy under `mobGriefing`;
//!   else grass below -> `levelEvent(**2001**, below, grass id)` + grass ->
//!   dirt under `mobGriefing`; `mob.ate()` runs UNCONDITIONALLY in both
//!   branches).
//! - `world/entity/animal/sheep/Sheep.java`: `registerGoals` 75-89
//!   (EatBlockGoal at priority 5), `DATA_WOOL_ID` 64 (index 18; bits 0-3
//!   color, bit 0x10 sheared — `setSheared` 258-265), `ate` 294-301
//!   (`setSheared(false)` + baby `ageUp(60)`), `mobInteract` 144-166 (SHEARS
//!   + `readyForShearing` = !isSheared && !isBaby -> `shear` + durability
//!   1; otherwise CONSUME), `shear` 168-182 (`SHEEP_SHEAR` via
//!   `playSound(null, this, ...)` -> `ClientboundSoundEntityPacket` at
//!   SoundSource.PLAYERS 1.0/1.0 + `shearing/sheep` loot drops +
//!   `setSheared(true)`), `finalizeSpawn` 303-306 (random color — the drop
//!   name varies, only the `_wool` suffix is stable).
//! - `world/entity/animal/cow/AbstractCow.java` `mobInteract` 93-105:
//!   BUCKET && !isBaby -> `player.playSound(COW_MILK, 1.0F, 1.0F)` +
//!   `ItemUtils.createFilledResult` (consume 1; empty hand -> the returned
//!   MILK_BUCKET) + `setItemInHand(MAIN_HAND)`; baby -> `super` (Animal:
//!   bucket is not food -> PASS, nothing consumed).
//! - `world/item/ItemUtils.java` `createFilledResult` 20-32 (survival:
//!   `consume(1)`; creative keeps the bucket — the test player is survival).
//! - `world/entity/player/Player.java` `playSound` 401-403: the 3-arg form
//!   passes `this` as the EXCEPT entity; `world/level/ServerLevel.java`
//!   `playSeededSound` 1117-1128 + `server/players/PlayerList.java`
//!   `broadcast` 670-685 (`player != except`): the acting player is
//!   EXCLUDED from the broadcast — the COW_MILK packet never reaches the
//!   player who milked (the only player in these tests). `getSoundSource`
//!   406-408 (PLAYERS) would be the source had it been sent.
//! - `world/entity/LivingEntity.java` `setItemInHand` 2390-2399 ->
//!   `setItemSlot(MAINHAND)` — the player container sync (window 0 slot 36)
//!   carries the swap to the client (the harness `slot(36)` reader).
//! - `unz/data/minecraft/tags/block/edible_for_sheep.json`,
//!   `unz/data/minecraft/loot_table/shearing/sheep.json` (alternatives by
//!   color -> `<color>_wool` drops).
//! - `sounds/SoundEvents.java:1424` (`entity.sheep.shear`), 452
//!   (`entity.cow.milk`).
use super::edge_breed_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "InteractOp";

async fn rig(b: &Backend, pos: [f64; 3]) -> Client {
    let a = op_player(b, OP, pos).await;
    b.freeze().await;
    a
}

/// A 4x1 stone room: interior blocks (1..4, cz) at y 64, walls at x 0/5
/// (z = cz) and z = cz +/- 1 (x 0..5), y 64-65, floor the flat-world grass
/// at y 63. Three sheep occupy x 1..3 and the operator stands at x 4 —
/// INSIDE the room, so SmolMC's `visible_line` interact gate
/// (`can_be_hit`, replication/mobs.rs:382-399 — a check vanilla does not
/// have) is satisfied for every sheep (<= 2.65 < 3.0 reach). NOTE: the
/// operator must NOT teleport between sheep — SmolMC's interact gate keys
/// off a player snapshot that does not survive the harness `place` move
/// reliably (the second pen's sheep silently refuses the shear); the single
/// stationary rig is the proven pattern.
async fn pen4(b: &Backend, cz: i32) {
    for y in 64..=65 {
        for x in 0..=5 {
            b.set_block([x, y, cz - 1], "stone", &[]).await;
            b.set_block([x, y, cz + 1], "stone", &[]).await;
        }
        b.set_block([0, y, cz], "stone", &[]).await;
        b.set_block([5, y, cz], "stone", &[]).await;
    }
}

// ---------------------------------------------------------------------------

/// VANILLA: `EatBlockGoal.canUse` 25-33 rolls 1/500 per adult sheep per
///   FULL AI tick — parity: `Mob.serverAiStep` 784-806 evaluates `canUse`
///   only on even `(tickCount + id)` ticks, an effective 1/1000 per real
///   tick; `start` 35-40 broadcasts EntityEvent 10 and arms the 20-tick
///   animation; `tick` 57-80 eats when the counter hits 2 — 18 decrements
///   at one per TWO real ticks = ~34-36 real ticks later: grass below
///   becomes dirt with LevelEvent **2001** (under `mobGriefing`, on by
///   default) and `Sheep.ate()` 294-301 clears the sheared bit (0x10) of
///   `DATA_WOOL` (index 18). Shearing first (`Sheep.mobInteract` 144-166 +
///   `shear` 168-182) makes the regrowth observable: the sheared bit sets,
///   a `SHEEP_SHEAR` SoundEntity packet (PLAYERS 1.0/1.0,
///   entity-referenced — `playSound(null, this, ...)`) and a
///   `<color>_wool` item drop appear.
/// PATH: three adult sheep in a 4x1 room (operator inside, SmolMC interact
/// LOS gate), all sheared, then up to 2800 ticks of waiting
/// (P(no eat start) = (1 - 3/1000)^2800 ~= 2e-4).
/// EXPECT: each shear sets bit 0x10 and emits exactly one SHEEP_SHEAR
///   SoundEntity (source 7, 1.0, 1.0, id = that sheep) plus a `_wool` item
///   near the sheep; within 2800 ticks some sheep emits EntityEvent 10;
///   ~34-36 ticks after that first event the eating sheep's sheared bit is
///   CLEAR and one LevelEvent 2001 fires at a pen floor block (x 1..4,
///   y 63, z = cz).
/// WHY: three sheep triple the per-tick chance so the bounded window stays
///   tight; the 2001 position pins the "block below" target (not the block
///   at the sheep); the bit transition (set -> clear) is the regrowth proof.
/// DETECTS: missing EatBlockGoal, wrong animation length, regrowth not
///   clearing the sheared bit, missing 2001, grass not replaced (indirect:
///   2001 only fires on the grass->dirt branch), missing shear sound/drop.
/// LIMITS: the stock witness costs up to 2800 single ticks (the per-tick
///   EntityEvent 10 stamp anchors the +28..+42 window; bulk steps would
///   smear the anchor on stock). The grass->dirt block change itself is not
///   on the wire (no block-update decoding in the harness) — the 2001 event
///   is its observable proxy. The random wool color is not asserted (only
///   the `_wool` suffix).
async fn sc_sheep_regrow_wool_after_eating_grass(b: &Backend) {
    let a = rig(b, [4.5, 64.0, 0.5]).await;
    pen4(b, 0).await;
    let mut sheep_ids = Vec::new();
    for x in [1.5, 2.5, 3.5] {
        let (_, id, _, _) = summon_wait(b, &a, "sheep", [x, 64.0, 0.5], "{}").await;
        sheep_ids.push(id);
    }
    b.tick(2).await;
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;

    // Shear all three: bit sets, sound + wool drop each.
    let item_kind = vanilla::entity_type("item");
    let shear_sound = vanilla::sound("entity.sheep.shear");
    for (i, &sheep) in sheep_ids.iter().enumerate() {
        let m = a.mark();
        poke(b, &a, sheep).await;
        steps(b, 4).await;
        let flag = meta_byte(&a, sheep, IDX_WOOL);
        assert!(
            flag.map(|f| f & 0x10 != 0).unwrap_or(false),
            "vanilla: shearing sets the sheared bit (0x10) of DATA_WOOL \
             (Sheep.java:181, setSheared 258-265); sheep #{sheep} flag {flag:?}"
        );
        let ev = a.events_since(m);
        // The shear sound: vanilla sends it as the ENTITY-referenced
        // `ClientboundSoundEntityPacket` (`playSound(null, this, ...)` ->
        // `playSeededSound(except, sourceEntity, ...)`, ServerLevel.java
        // 1131-1142); SmolMC currently sends a positional
        // `ClientboundSoundPacket` at the sheep (recorded discrepancy —
        // area doc). Both variants carry source/volume/pitch, so those are
        // asserted on whichever arrives; the entity reference is asserted
        // when the vanilla packet type is the one sent.
        let sounds: Vec<_> = ev
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SoundEntity {
                    sound,
                    inline,
                    source,
                    id,
                    volume,
                    pitch,
                    ..
                } if *sound == shear_sound
                    || inline.as_deref() == Some("minecraft:entity.sheep.shear") =>
                {
                    Some((*source, *volume, *pitch, Some(*id)))
                }
                Cb::Sound {
                    sound,
                    inline,
                    source,
                    volume,
                    pitch,
                    ..
                } if *sound == shear_sound
                    || inline.as_deref() == Some("minecraft:entity.sheep.shear") =>
                {
                    Some((*source, *volume, *pitch, None))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            sounds.len(),
            1,
            "vanilla: exactly one SHEEP_SHEAR per shear \
             (Sheep.java:170, playSound(null, this, ...)):\n{}",
            fmt_events(&ev)
        );
        let (source, volume, pitch, sound_id) = sounds[0];
        assert_eq!(
            source, SRC_PLAYERS,
            "the shear sound is PLAYERS (7) (Sheep.java:170)"
        );
        assert_eq!(
            (volume, pitch),
            (1.0, 1.0),
            "volume 1.0, pitch 1.0 (Sheep.java:170)"
        );
        if let Some(sound_id) = sound_id {
            assert_eq!(
                sound_id, sheep,
                "the SoundEntity references the sheared sheep"
            );
        }
        let wool_drop = added(&ev, item_kind)
            .into_iter()
            .find(|(_, _, pos, _)| {
                let dx = pos[0] - (i as f64 + 1.5);
                let dz = pos[2] - 0.5;
                dx * dx + dz * dz < 4.0
            })
            .map(|(_, id, _, _)| item_data(&ev, id))
            .flatten();
        let is_wool = wool_drop
            .as_ref()
            .map(|(name, _)| name.ends_with("_wool"))
            .unwrap_or(false);
        assert!(
            is_wool,
            "vanilla: shearing drops the sheep's wool (shearing/sheep.json \
             alternatives by color); sheep #{sheep} drop {wool_drop:?}"
        );
    }

    // Wait for the eating goal: EntityEvent 10 on any of the three. The
    // 1/500 roll is per FULL AI tick (parity — Mob.serverAiStep 784-806
    // evaluates canUse only on even `(tickCount + id)` ticks), i.e. an
    // effective 1/1000 per real tick per sheep: P(no start in W ticks) =
    // (1 - 3/1000)^W -> 1.5% at W=1400, 0.02% at W=2800. Stock2's late
    // t1338 start was the tail of that distribution.
    let m = a.mark();
    let ev = await_event(b, &a, m, 2800, "an EntityEvent 10 (eat start)", |ev| {
        ev.iter().any(|e| match &e.pkt {
            Cb::EntityEvent { id, event } if *event == 10 => sheep_ids.contains(id),
            _ => false,
        })
    })
    .await;
    let (t10, eater) = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityEvent { id, event } if *event == 10 && sheep_ids.contains(id) => {
                Some((e.tick, *id))
            }
            _ => None,
        })
        .expect("the EntityEvent 10");

    // Parity: EatBlockGoal advances ONLY on full AI ticks — Mob.serverAiStep
    // (Mob.java:784-806) alternates `(tickCount + id) % 2`, and on odd
    // id-based ticks GoalSelector.tickRunningGoals(false) skips goals that
    // do not `requiresUpdateEveryTick` (GoalSelector.java:142-144);
    // EatBlockGoal does not override it. The 20->2 eat animation is 18
    // decrements at one per TWO real ticks = ~34-36 real ticks, so wait
    // the 2001 out (bounded) instead of a fixed short settle — stock1/2's
    // "flag still set, 2001 empty" was the steps(24) window ending ten
    // ticks before the parity-gated eat tick.
    let _ = await_event(b, &a, m, 60, "the eat completes (LevelEvent 2001)", |ev| {
        !level_events(ev, 2001).is_empty()
    })
    .await;
    steps(b, 4).await; // the flag-clear packet rides the eat tick
    let all = a.events_since(m);
    let e2001 = level_events(&all, 2001);
    let flag = meta_byte(&a, eater, IDX_WOOL);
    assert!(
        flag.map(|f| f & 0x10 == 0).unwrap_or(false),
        "vanilla: `ate()` clears the sheared bit (Sheep.java:294-301); \
         eater #{eater} flag {flag:?} after the eat window (t10 = {t10}); \
         LevelEvents 2001 so far: {e2001:?}; events since the eat start:\n{}",
        fmt_events(&all[all.len().saturating_sub(60)..])
    );
    let in_window: Vec<_> = e2001
        .iter()
        .filter(|(t, _)| *t >= t10 + 28 && *t <= t10 + 42)
        .filter(|(_, pos)| (1..=4).contains(&pos[0]) && pos[1] == 63 && pos[2] == 0)
        .collect();
    assert!(
        !in_window.is_empty(),
        "vanilla: ~34 ticks after the eat start (parity-gated 20->2 \
         animation: 18 decrements at one per two real ticks) the grass \
         below turns to dirt with LevelEvent 2001 at the block below \
         (EatBlockGoal.tick 63-88); eater #{eater} t10 = {t10}, \
         2001s = {e2001:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractCow.mobInteract` 93-105: a bucket on an ADULT cow ->
///   `player.playSound(COW_MILK, 1.0F, 1.0F)` + `createFilledResult`
///   (consume 1 -> the hand becomes the MILK_BUCKET, container-synced to
///   slot 36) — BUT `Player.playSound` 401-403 passes `this` as the
///   exclusion and `PlayerList.broadcast` 670-685 skips `except`: the
///   milking player NEVER receives the COW_MILK packet (with one player
///   online the sound reaches nobody). A bucket on a BABY falls through to
///   `Animal.mobInteract` (bucket is not food -> PASS): nothing consumed,
///   no milk.
/// PATH: adult cow + baby cow (`{Age:-24000}`) in one 2x2 room (operator
/// inside); bucket fed
///   to the adult, then to the baby; wheat on the baby afterwards as the
///   positive reachability trigger (the age-up branch consumes and emits
///   the 10-particle HAPPY_VILLAGER burst).
/// EXPECT: adult: slot 36 becomes milk_bucket x1 and NO COW_MILK sound is
///   ever addressed to the operator. Baby: slot 36 stays bucket x1 (no
///   milk_bucket, no COW_MILK); the follow-up wheat is consumed (4 -> 3)
///   and emits exactly 10 HAPPY_VILLAGER particles within 45 ticks —
///   proving the interact reached the baby, so the baby's silence was a
///   real vanilla refusal, not a missed packet.
/// WHY: the wheat trigger satisfies the negative-assertion rule inside the
///   same scenario; the adult control proves the trigger (bucket interact)
///   works on this exact rig.
/// DETECTS: milking a baby, missing milk swap, missing consumption, a
///   COW_MILK packet leaking to the actor (exclusion regression), the
///   bucket branch firing for non-bucket items.
/// LIMITS: SmolMC summon ignores the Age tag (LXM-05): the "baby" arrives
///   adult there and the test fails at the baby-flag precondition — the
///   recorded defect class. The COW_MILK absence assertion is exact on
///   stock by construction (`player != except`); on an implementation that
///   sends it, the discrepancy is real (the actor must not receive it).
async fn sc_bucket_milk_only_the_adult_cow(b: &Backend) {
    let a = rig(b, [1.5, 64.0, 0.5]).await;
    // 2x2 room shared with the operator (SmolMC interact LOS gate — see the
    // love-mode test in edge_breed_breeding): cow (2,0), baby (2,1).
    pen2(b, 1, 0).await;
    let (_, cow, _, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    inventory(b, &a, OP, &[(0, "bucket", 1)]).await;

    // Adult: the swap happens, the sound does not reach the actor.
    let m1 = a.mark();
    poke(b, &a, cow).await;
    steps(b, 4).await;
    let s = slot(&a, 36);
    assert_eq!(
        (s.name(), s.count),
        ("milk_bucket", 1),
        "vanilla: `createFilledResult` consumes the bucket and the hand \
         becomes the milk bucket (AbstractCow.java:98-100, ItemUtils.java \
         30-32); slot 36 = {:?}",
        s.name()
    );
    let ev1 = a.events_since(m1);
    assert!(
        sounds_named(&ev1, "entity.cow.milk").is_empty(),
        "vanilla: `player.playSound` excludes the actor \
         (Player.java:401-403 -> PlayerList.broadcast 670-685 `player != \
         except`): the milking player never receives COW_MILK:\n{}",
        fmt_events(&ev1)
    );

    // Baby: the same bucket interaction is refused.
    inventory(b, &a, OP, &[(0, "bucket", 1)]).await;
    let (_, baby, _, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 1.5], "{Age:-24000}").await;
    b.tick(2).await;
    assert_eq!(
        meta_bool(&a, baby, IDX_BABY),
        Some(true),
        "PRECONDITION: `/summon cow {{Age:-24000}}` loads the Age tag \
         (AgeableMob.readAdditionalSaveData 176-184) and flips DATA_BABY \
         (index 16); a summon that ignores Age cannot run this scenario \
         (LXM-05/ENT-edge_phys-01)"
    );
    let m2 = a.mark();
    poke(b, &a, baby).await;
    steps(b, 4).await;
    let s2 = slot(&a, 36);
    assert_eq!(
        (s2.name(), s2.count),
        ("bucket", 1),
        "vanilla: a baby cow falls through to `super.mobInteract` — the \
         bucket is not food, nothing is consumed and no milk exists \
         (AbstractCow.java:96,103)"
    );
    assert!(
        sounds_named(&a.events_since(m2), "entity.cow.milk").is_empty(),
        "vanilla: no COW_MILK for the refused baby interaction"
    );

    // Positive trigger: wheat on the same baby consumes and bursts.
    inventory(b, &a, OP, &[(0, "wheat", 4)]).await;
    let m3 = a.mark();
    poke(b, &a, baby).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: the age-up feed consumes 1 wheat (Animal.java:163-164)"
    );
    await_event(b, &a, m3, 45, "the forced-age HAPPY_VILLAGER burst", |ev| {
        count_particles(ev, "happy_villager") >= 1
    })
    .await;
    steps(b, 44).await;
    let happy = count_particles(&a.events_since(m3), "happy_villager");
    assert_eq!(
        happy, 10,
        "vanilla: `ageUp(..., true)` arms forcedAgeTimer 40 -> 10 particles \
         (AgeableMob.aiStep 201-207); the burst proves the interact reached \
         the baby; got {happy}"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleInteract` 2126-2137 gates a
///   mob interaction on DISTANCE only —
///   `player.isWithinEntityInteractionRange(targetBounds, 3.0D)` — with no
///   line-of-sight check: shearing a sheep through a solid wall works (the
///   sheared bit sets + the SHEEP_SHEAR sound plays).
/// PATH: operator at (0.5, 64, 0.5); a 1-thick stone wall at x = 1
///   (y 64-65); a sheep at (3.5, 64, 0.5) — 2.65 blocks from the operator's
///   eye to the sheep's bounding box, wall in between.
/// EXPECT: the shear is accepted: the wool byte (index 18) carries bit 0x10
///   within 4 ticks and exactly one SHEEP_SHEAR sound (source 7, 1.0, 1.0).
/// WHY: the distance-only gate IS the vanilla contract; because SmolMC
///   implements shearing (`replication/mobs/husbandry.rs`), this scenario
///   isolates the gate: a clear-LOS shear sets the bit just like this one,
///   so an added raytrace/LOS gate (`can_be_hit` -> `visible_line`,
///   replication/mobs.rs:382-399) shows up as the bit staying 0 — the
///   failing test is the defect report.
/// DETECTS: an interact LOS/raytrace gate that vanilla does not have.
/// LIMITS: this is the ONLY scenario in the slice that intentionally fails
///   on SmolMC today; every other interact scenario keeps player and mob
///   inside one pen so the gate cannot mask the mechanic under test. The
///   wheat/love variant of this case was replaced: SmolMC has no love path
///   at all (LXM-03), so a wheat feed could not distinguish the gate from
///   the missing love mode. The stock witness validates the vanilla
///   expectation (distance-only accept).
async fn sc_shear_through_a_solid_wall(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    // 1-thick wall between operator and sheep.
    for y in 64..=65 {
        b.set_block([1, y, 0], "stone", &[]).await;
    }
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let (_, sheep, _, _) = summon_wait(b, &a, "sheep", [3.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let m = a.mark();
    poke(b, &a, sheep).await;
    steps(b, 4).await;
    let flag = meta_byte(&a, sheep, IDX_WOOL);
    assert!(
        flag.map(|f| f & 0x10 != 0).unwrap_or(false),
        "vanilla: the distance-only gate accepts the shear through the wall \
         (handleInteract 2137 -> Sheep.mobInteract 144-166 -> shear 168-182); \
         the sheared bit must be set; flag {flag:?}"
    );
    let sounds = sounds_named(&a.events_since(m), "entity.sheep.shear");
    assert_eq!(
        sounds.len(),
        1,
        "vanilla: exactly one SHEEP_SHEAR per shear (Sheep.java:170):\n{}",
        fmt_events(&a.events_since(m))
    );
    a.assert_healthy();
}

dual! {
    sheep_regrow_wool_after_eating_grass / stock_sheep_regrow_wool_after_eating_grass => sc_sheep_regrow_wool_after_eating_grass();
    bucket_milk_only_the_adult_cow / stock_bucket_milk_only_the_adult_cow => sc_bucket_milk_only_the_adult_cow();
    shear_through_a_solid_wall / stock_shear_through_a_solid_wall => sc_shear_through_a_solid_wall();
}
