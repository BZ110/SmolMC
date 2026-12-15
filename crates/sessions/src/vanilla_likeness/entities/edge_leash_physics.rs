//! 26.3 leash interactions, ownership, creative/shears, riding exclusion,
//! holder loss, elastic pull (`Camel`), and quad-holder (`HappyGhast`).
//!
//! VANILLA (`unz/`):
//! - `world/entity/Entity.java:2465-2602` (`interact`, `shearOffAllLeashConnections`)
//! - `world/entity/Leashable.java:58-218,315-350` (`tickLeash`, `restoreLeashFromSave`, `setLeashedTo`)
//! - `world/entity/Mob.java:1407-1415` (`startRiding` -> `dropLeash`)
//! - `world/entity/animal/camel/Camel.java:396-402,572-606` (`onElasticLeashPull` -> `standUp`)
//! - `world/entity/animal/happyghast/HappyGhast.java:76,422-429,525-546` (`IS_LEASH_HOLDER` idx 18, `10.0`/`16.0`)

use super::edge_leash_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};

/// VANILLA:
/// - `Entity.interact` (`Entity.java:2466-2503`): sneaking (`sneaking=true`) on an
///   adult `Leashable` transfers all player-held mobs in 32x32x32 to that entity
///   and plays `SoundEvents.LEAD_TIED` (`NEUTRAL=6`, `1.0/1.0`); rejected on babies
///   (`le.isBaby()` check at `Entity.java:2473`) and non-leashable targets (`armor_stand`).
/// - `Entity.interact` (`Entity.java:2507-2509,2561-2602`): `SHEARS` on a mob/boat
///   drops BOTH its own incoming leash AND all entities leashed TO it (works in
///   Creative too!), plays `SoundEvents.SHEARS_SNIP` (`PLAYERS=7`, `1.0/1.0`), and
///   damages shears by 1 (`hurtAndBreak(1, player, hand)`).
/// - `Entity.interact` (`Entity.java:2524-2528`): unleashing in Creative calls
///   `removeLeash()` (NO `lead` item drop) while Survival calls `dropLeash()` (drops `lead`).
/// EXPECT: baby cow and `armor_stand` reject sneak transfer; adult cow receives `pig`;
///   shearing `adult_cow` severs both links and drops 2 leads with `SHEARS_SNIP`; Creative
///   leash preserves lead count and drops 0 items on direct release, whereas Creative
///   shearing still drops the lead via `Entity.java:2507-2509`.
/// DETECTS: broken sneak-to-mob re-leashing, baby bypass, missing bidirectional shear
///   cutting, or Creative unleashes dropping extra leads.
async fn sc_leash_sneak_transfer_shears_and_creative(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;

    let (_, pig, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 3.0], "{NoAI:1b}").await;
    let (_, adult_cow, _, _) = summon_wait_trim(b, &a, "cow", [4.5, 64.0, 3.0], "{NoAI:1b}").await;
    let (_, baby_cow, _, _) =
        summon_wait_trim(b, &a, "cow", [4.5, 64.0, 4.5], "{NoAI:1b,Age:-24000}").await;
    let (_, stand, _, _) =
        summon_wait_trim(b, &a, "armor_stand", [4.5, 64.0, 2.0], "{NoGravity:1b}").await;

    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let m0 = a.mark();
    poke(b, &a, pig).await;
    await_link_for(b, &a, m0, pig, a.entity(), 10, "pig leashed to player").await;

    // 1) Sneaking on baby cow / non-leashable armor_stand must NOT transfer pig.
    for target in [baby_cow, stand] {
        let mr = a.mark();
        a.send(out::interact(target, 0, [0.0, 0.5, 0.0], true));
        assert_no_link_for(b, &a, mr, pig, 3, "baby/armor_stand sneak transfer reject").await;
    }

    // 2) Sneaking on adult cow transfers pig -> cow (`SetEntityLink(pig, adult_cow)` + LEAD_TIED).
    clear(b, &a, OP).await;
    let mt = a.mark();
    a.send(out::interact(adult_cow, 0, [0.0, 0.5, 0.0], true));
    let ev_tr = await_link_for(b, &a, mt, pig, adult_cow, 10, "sneak transfer pig -> cow").await;
    assert_sound(
        &ev_tr,
        "item.lead.tied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "sneak transfer",
    );

    // 3) Now also leash `adult_cow` -> player (so cow has outgoing AND incoming leash!),
    // switch shears in hand, and shear `adult_cow` -> cuts BOTH links!
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let mc = a.mark();
    poke(b, &a, adult_cow).await;
    await_link_for(
        b,
        &a,
        mc,
        adult_cow,
        a.entity(),
        10,
        "cow leashed to player",
    )
    .await;

    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let msh = a.mark();
    poke(b, &a, adult_cow).await;
    let ev_sh = await_event(
        b,
        &a,
        msh,
        10,
        "shearing cuts both pig->cow and cow->player",
        |ev| links_for(ev, pig).contains(&0) && links_for(ev, adult_cow).contains(&0),
    )
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage().unwrap_or(0), 1, "shears worn by 1");
    assert_eq!(item_drops(&ev_sh), 2, "both cut leashes drop leads");
    assert_sound(
        &ev_sh,
        "item.shears.snip",
        SRC_PLAYERS,
        1.0,
        1.0,
        "entity shear",
    );

    // 4) Creative attach preserves lead count; Creative release calls removeLeash() (0 item drops).
    cmd(
        b,
        &a,
        "gamemode creative @s",
        "commands.gamemode.success.self",
    )
    .await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let mcr = a.mark();
    poke(b, &a, pig).await;
    await_link_for(b, &a, mcr, pig, a.entity(), 10, "creative attach").await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1, "creative lead stack is not consumed");

    let mrel = a.mark();
    poke(b, &a, pig).await;
    let ev_rel = await_link_for(b, &a, mrel, pig, 0, 10, "creative release").await;
    assert_eq!(
        item_drops(&ev_rel),
        0,
        "creative release (removeLeash) drops 0 lead items:\n{}",
        fmt_events(&ev_rel)
    );
    assert_sound(
        &ev_rel,
        "item.lead.untied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "creative untie",
    );

    // Verify SHEARS still cuts & calls dropLeash() even when actor is in Creative.
    let mcr2 = a.mark();
    poke(b, &a, pig).await;
    await_link_for(b, &a, mcr2, pig, a.entity(), 10, "creative re-attach").await;
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let mcsh = a.mark();
    poke(b, &a, pig).await;
    let ev_csh = await_link_for(b, &a, mcsh, pig, 0, 10, "creative shears still cut").await;
    assert_eq!(
        item_drops(&ev_csh),
        1,
        "Entity.shearOffAllLeashConnections calls dropLeash even in Creative:\n{}",
        fmt_events(&ev_csh)
    );
    assert_sound(
        &ev_csh,
        "item.shears.snip",
        SRC_PLAYERS,
        1.0,
        1.0,
        "creative shear",
    );
    a.assert_healthy();
}

/// VANILLA:
/// - Ownership & re-leash (`Entity.java:2539-2554`): another `Player` CANNOT steal
///   an entity already held by `Player A` (`!(leashHolder instanceof Player)` guard),
///   whereas `Player B` CAN re-leash an entity held by a non-Player (`leash_knot` / mob),
///   calling `dropLeash()` on the old holder first (1 lead drop + `SetEntityLink(pig, B)`).
/// - Riding exclusion:
///   - `Leashable.setLeashedTo` (`Leashable.java:346-348`): if `entity.isPassenger()`,
///     calls `entity.stopRiding()` (`SetPassengers(vehicle, [])`).
///   - `Mob.startRiding` (`Mob.java:1407-1415`): riding a vehicle while leashed calls
///     `this.dropLeash()` (`SetEntityLink(mob, 0)` + 1 lead drop).
/// EXPECT: `Bob` fails to steal `pig` held by `LeashOp`; `Bob` succeeds after `pig`
///   transfers to `cow` (with old lead drop); mounting drops leash; leashing dismounts.
/// DETECTS: player leash stealing, blocking re-leash from non-player holders, or allowing
///   simultaneously riding + being leashed.
async fn sc_leash_ownership_releash_and_riding_exclusion(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    let bob = op_player(b, "Bob", [4.5, 64.0, 3.5]).await;

    let (_, pig, _, _) = summon_wait_trim(b, &a, "pig", [3.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, cow, _, _) = summon_wait_trim(b, &a, "cow", [4.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, boat, _, _) = summon_wait_trim(b, &a, "oak_boat", [2.5, 64.0, 4.5], "").await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    inventory(b, &bob, "Bob", &[(0, "lead", 1)]).await;

    // A leashes pig; Bob tries to steal -> rejected.
    let ma = a.mark();
    poke(b, &a, pig).await;
    await_link_for(b, &a, ma, pig, a.entity(), 10, "A leashes pig").await;

    let mb_steal = bob.mark();
    poke(b, &bob, pig).await;
    assert_no_link_for(
        b,
        &bob,
        mb_steal,
        pig,
        3,
        "Bob cannot steal A's leashed pig",
    )
    .await;
    super::edge_interact_support::refresh_hand(b, &bob).await;
    assert_eq!(
        slot(&bob, 36).count,
        1,
        "Bob's lead untouched on steal reject"
    );

    // Sneak-transfer pig to non-player holder `cow`, then Bob re-leashes pig from cow -> allowed!
    let ms = a.mark();
    a.send(out::interact(cow, 0, [0.0, 0.5, 0.0], true));
    await_link_for(b, &a, ms, pig, cow, 10, "pig transferred to cow").await;

    let mb_take = bob.mark();
    poke(b, &bob, pig).await;
    let ev_take = await_event(b, &bob, mb_take, 10, "Bob re-leashes pig from cow", |ev| {
        links_for(ev, pig).contains(&bob.entity())
    })
    .await;
    assert!(
        item_drops(&ev_take) >= 1,
        "re-leashing from non-player holder drops old lead before attaching"
    );

    // Riding exclusion (1): leashed `pig` mounts `boat` -> Mob.startRiding drops leash.
    let m_ride = bob.mark();
    cmd(
        b,
        &a,
        "ride @e[type=minecraft:pig,limit=1] mount @e[type=minecraft:oak_boat,limit=1]",
        "commands.ride.mount.success",
    )
    .await;
    let ev_ride = await_event(b, &bob, m_ride, 10, "mounting boat drops pig leash", |ev| {
        links_for(ev, pig).contains(&0)
            && set_passengers_events(ev)
                .iter()
                .any(|(_, v, ps)| *v == boat && *ps == vec![pig])
    })
    .await;
    assert!(item_drops(&ev_ride) >= 1, "Mob.startRiding calls dropLeash");

    // Riding exclusion (2): leashing passenger `pig` in `boat` calls `stopRiding()`.
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let m_stop = a.mark();
    poke(b, &a, pig).await;
    await_event(
        b,
        &a,
        m_stop,
        10,
        "setLeashedTo dismounts passenger",
        |ev| {
            links_for(ev, pig).contains(&a.entity())
                && set_passengers_events(ev)
                    .iter()
                    .any(|(_, v, ps)| *v == boat && ps.is_empty())
        },
    )
    .await;
    a.assert_healthy();
    bob.assert_healthy();
}

/// VANILLA (`Leashable.java:88-116,153-168`):
/// - When holder becomes `!canInteractWithLevel()` (spectator or dead player),
///   `tickLeash` on the next tick calls `dropLeash()` (`SetEntityLink(*, 0)` + drop).
/// - Unresolved saved UUID (`{leash:{UUID:[I;1,2,3,4]}}`) waits until
///   `entity.tickCount > 100` (tick 101 -> drops 1 `lead`, no `SetEntityLink` ever
///   sent since `leashHolder` remained null).
/// EXPECT: spectator mode and player death unlink `pig` within 10 ticks; unresolved saved
///   UUID emits 0 drops across 95 ticks, then drops 1 `lead` past `tickCount > 100`.
/// DETECTS: keeping leashes active on spectators/dead holders, or failing/prematurely
///   dropping delayed saved UUID leashes around the 100-tick grace cutoff.
async fn sc_leash_holder_loss_and_delayed_uuid_timeout(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    let bob = op_player(b, "Bob", [4.5, 64.0, 3.5]).await;

    let (_, pig, _, _) = summon_wait_trim(b, &a, "pig", [4.5, 64.0, 2.5], "{NoAI:1b}").await;
    inventory(b, &bob, "Bob", &[(0, "lead", 1)]).await;
    let mb = a.mark();
    poke(b, &bob, pig).await;
    await_link_for(b, &a, mb, pig, bob.entity(), 10, "Bob leashes pig").await;

    // 1) Spectator mode triggers `!leashHolder.canInteractWithLevel()` -> next tick drops leash.
    let m_spec = a.mark();
    cmd(
        b,
        &a,
        "gamemode spectator Bob",
        "commands.gamemode.success.other",
    )
    .await;
    let ev_spec = await_link_for(b, &a, m_spec, pig, 0, 5, "spectator Bob loses leash").await;
    assert!(item_drops(&ev_spec) >= 1);

    // Re-leash with surviving Bob and kill Bob -> dead player also unleashes next tick.
    cmd(
        b,
        &a,
        "gamemode survival Bob",
        "commands.gamemode.success.other",
    )
    .await;
    inventory(b, &bob, "Bob", &[(0, "lead", 1)]).await;
    let mb2 = a.mark();
    poke(b, &bob, pig).await;
    await_link_for(b, &a, mb2, pig, bob.entity(), 10, "Bob re-leashes pig").await;

    let m_kill = a.mark();
    a.send(out::chat_command("kill Bob"));
    let ev_kill = await_link_for(b, &a, m_kill, pig, 0, 10, "killed Bob loses leash").await;
    assert!(item_drops(&ev_kill) >= 1);

    // 2) Delayed unresolved UUID `{leash:{UUID:[I;1,2,3,4]}}`:
    // Summon fresh cow (`tickCount` starts at 0) -> no drop for <= 98 ticks, drops lead
    // right at `tickCount > 100` (tick 101) with NO SetEntityLink ever emitted.
    let m_bogus = a.mark();
    let (_, bogus_cow, _, _) = summon_wait_trim(
        b,
        &a,
        "cow",
        [8.5, 64.0, 3.5],
        "{NoAI:1b,leash:{UUID:[I;1,2,3,4]}}",
    )
    .await;
    steps(b, 95).await;
    let early = a.events_since(m_bogus);
    assert_eq!(
        item_drops(&early),
        0,
        "unresolved leash UUID must wait past tickCount <= 100 before dropping:\n{}",
        fmt_events(&early)
    );
    let late = await_event(
        b,
        &a,
        m_bogus,
        15,
        "delayed leash drops lead at tickCount > 100",
        |ev| item_drops(ev) >= 1,
    )
    .await;
    assert!(
        links_for(&late, bogus_cow).is_empty(),
        "unresolved delayed leash never acquired a holder, so emits no SetEntityLink"
    );
    a.assert_healthy();
}

/// VANILLA:
/// - `Camel.onElasticLeashPull` (`Camel.java:396-402,580-606`): sitting camel
///   (`{NoAI:1b,LastPoseTick:-1L}` -> after 45 ticks `!isInPoseTransition()`)
///   pulled past `6.0 - 0.6 - 1.7 = 3.7` triggers `standUp()` -> `Pose.STANDING` (0),
///   `Camel.LAST_POSE_CHANGE_TICK` (idx 20) > 0, and `entity.camel.stand`.
/// - `HappyGhast`: `IS_LEASH_HOLDER` (`HappyGhast.java:76,422-429,541-546`) is index 18.
///   Leashing `oak_boat` (`supportQuadLeash() == true`) onto `happy_ghast` sets
///   `IS_LEASH_HOLDER = true` (even under `NoAI:1b`, because `HappyGhast.tick()`
///   updates `leashHolderTime`), and after unlinking, drains after ~5 ticks back to `false`.
/// - `HappyGhast` leashed to player overrides `leashSnapDistance()` = 16.0 (`HappyGhast.java:530-532`)
///   so at distance ~14.0 (> 12.0 default, < 16.0 custom) it stays linked, then at ~19.5 (> 16.0)
///   it snaps (`SoundEvents.LEAD_BREAK` = `item.lead.break`, `Leashable.java:176`: `NEUTRAL=6`, `1.0`, `1.0`).
/// EXPECT: sitting `camel` stands (`Pose.STANDING`, idx 20 > 0, `entity.camel.stand`) at dist ~8.0;
///   leashing `oak_boat` -> `happy_ghast` flips `IS_LEASH_HOLDER` (idx 18) to `true` and drains to
///   `false` after shearing; `happy_ghast` stays linked at ~14.0 and snaps with `item.lead.break` at ~19.5.
/// DETECTS: missing elastic pull hook on Camel, wrong `HappyGhast` metadata/tick
///   interaction, or hardcoded `12.0` snap distance ignoring per-entity `leashSnapDistance()`.
async fn sc_leash_camel_stand_and_happy_ghast_holder_and_snap(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;

    // 1) Sitting camel at [3.5, 64.0, 3.5] after gameTime >= 45 so `!isInPoseTransition()`.
    steps(b, 45).await;
    let (_, camel, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [3.5, 64.0, 3.5],
        "{NoAI:1b,LastPoseTick:-1L}",
    )
    .await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let mc = a.mark();
    poke(b, &a, camel).await;
    await_link_for(b, &a, mc, camel, a.entity(), 10, "camel leashed").await;

    // Pull player out to x=11.5 (distance ~8.0 >= slackDistance 6.0 so
    // computeDampenedSpringInteraction returns non-empty wrenches, and <= snap 12.0).
    let m_pull = a.mark();
    cmd(
        b,
        &a,
        "tp @s 11.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let ev_pull = await_event(b, &a, m_pull, 10, "elastic pull stands camel up", |ev| {
        matches!(
            paired_meta(ev, camel, IDX_POSE),
            Some(MetaValue::Pose(POSE_STANDING))
        ) && !sounds_named(ev, "entity.camel.stand").is_empty()
    })
    .await;
    assert!(
        matches!(
            meta(&a, camel, IDX_CAMEL_LAST_POSE_TICK),
            Some(MetaValue::Long(t)) if t > 0
        ),
        "standing camel must update LAST_POSE_CHANGE_TICK (idx 20) > 0:\n{}",
        fmt_events(&ev_pull)
    );
    kill_one(b, &a, "@e[type=minecraft:camel,limit=1]").await;

    // 2) HappyGhast as quad-leash holder (`oak_boat` leashed to `happy_ghast`) + custom 16.0 snap.
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    steps(b, 2).await;
    let (_, ghast, _, _) = summon_wait_trim(
        b,
        &a,
        "happy_ghast",
        [4.5, 65.0, 3.5],
        "{NoAI:1b,NoGravity:1b}",
    )
    .await;
    // Keep boat away from player at [3.5, 64.0, 3.5] to avoid AbstractBoat.tick auto-mount.
    let (_, boat, _, _) =
        summon_wait_trim(b, &a, "oak_boat", [2.0, 64.0, 3.5], "{NoGravity:1b}").await;
    inventory(b, &a, OP, &[(0, "lead", 2)]).await;

    let mb = a.mark();
    poke(b, &a, boat).await;
    await_link_for(b, &a, mb, boat, a.entity(), 10, "boat leashed to player").await;

    let m_tr = a.mark();
    a.send(out::interact(ghast, 0, [0.0, 1.0, 0.0], true));
    await_event(
        b,
        &a,
        m_tr,
        10,
        "boat->ghast + HappyGhast.IS_LEASH_HOLDER=true",
        |ev| {
            links_for(ev, boat).contains(&ghast)
                && matches!(
                    paired_meta(ev, ghast, IDX_HAPPY_GHAST_LEASH_HOLDER),
                    Some(MetaValue::Bool(true))
                )
        },
    )
    .await;

    // Shear boat -> ghast stops being holder; after ~6 ticks leashHolderTime drains & idx 18 flips false.
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let m_un = a.mark();
    poke(b, &a, boat).await;
    await_event(
        b,
        &a,
        m_un,
        12,
        "HappyGhast.IS_LEASH_HOLDER drains to false",
        |ev| {
            matches!(
                paired_meta(ev, ghast, IDX_HAPPY_GHAST_LEASH_HOLDER),
                Some(MetaValue::Bool(false))
            )
        },
    )
    .await;

    // 3) HappyGhast leashed TO player has custom snap distance 16.0 (> 12.0 default!).
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let mg = a.mark();
    poke(b, &a, ghast).await;
    await_link_for(
        b,
        &a,
        mg,
        ghast,
        a.entity(),
        10,
        "happy_ghast leashed to player",
    )
    .await;

    // Move player to x=18.5 (center dist ~ 14.0 > 12.0 default, < 16.0 custom): MUST stay leashed!
    let m_14 = a.mark();
    cmd(
        b,
        &a,
        "tp @s 18.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    assert_no_link_for(
        b,
        &a,
        m_14,
        ghast,
        4,
        "happy_ghast stays leashed at dist ~14.0 (< 16.0)",
    )
    .await;

    // Move player to x=24.0 (center dist ~ 19.5 > 16.0): MUST snap with item.lead.break!
    let m_snap = a.mark();
    cmd(
        b,
        &a,
        "tp @s 24.0 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let ev_snap = await_link_for(b, &a, m_snap, ghast, 0, 5, "happy_ghast snaps > 16.0").await;
    assert_sound(
        &ev_snap,
        "item.lead.break",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "happy_ghast snap",
    );
    a.assert_healthy();
}

dual! {
    leash_sneak_shear_creative / leash_sneak_shear_creative_stock => sc_leash_sneak_transfer_shears_and_creative();
    leash_ownership_ride / leash_ownership_ride_stock => sc_leash_ownership_releash_and_riding_exclusion();
    leash_holder_timeout / leash_holder_timeout_stock => sc_leash_holder_loss_and_delayed_uuid_timeout();
    leash_camel_happy_ghast / leash_camel_happy_ghast_stock => sc_leash_camel_stand_and_happy_ghast_holder_and_snap();
}
