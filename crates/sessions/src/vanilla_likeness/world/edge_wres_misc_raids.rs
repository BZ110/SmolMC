//! The `raids` game rule (World residual pass, fork 5). Status: awaiting
//! independent validation.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`)
//! - `world/effect/BadOmenMobEffect.java` `applyEffectTick` (every tick):
//!   a non-spectator player in a village (`ServerLevel.isVillage(player
//!   .blockPosition())`) on a non-peaceful difficulty gets `RAID_OMEN` for
//!   600 ticks and `setRaidOmenPosition(blockPosition)`; Bad Omen ends.
//! - `world/effect/RaidOmenMobEffect.java`: applies when the remaining
//!   duration is 1 (`MobEffectInstance.tickServer`), calls
//!   `Raids.createOrExtendRaid(player, raidOmenPosition)`, clears the
//!   position and ends the effect.
//! - `world/entity/raid/Raids.java` `createOrExtendRaid`: returns null
//!   (no raid) when the `raids` rule is false; else (overworld
//!   `CAN_START_RAID` defaults true, `EnvironmentAttributes`) creates the
//!   raid. `tick`: every level tick, a raid is `stop()`ped when the rule is
//!   false (`Raid.stop` → `raidEvent.removeAllPlayers()`).
//! - `world/entity/raid/Raid.java`: the constructor makes the boss bar
//!   `ServerBossEvent(name event.minecraft.raid, RED, NOTCHED_10)` with
//!   progress 0.0F, cooldown 300; the first `tick` (raiders 0, waves left,
//!   cooldown 300) runs `updatePlayers`, which adds every valid player:
//!   `ClientboundBossEventPacket` ADD with that name, progress 0.0, color
//!   RED (ordinal 2), overlay NOTCHED_10 (ordinal 2), flags 0
//!   (`world/BossEvent.java` enums).
//! - Village: `ServerLevel.isVillage` = `PoiManager.sectionsToVillage <= 1`,
//!   counting only sections with an OCCUPIED village POI
//!   (`PoiManager.isVillageCenter`). A bed head is a `HOME` POI; a villager
//!   occupies it through `AcquirePoi` (core activity,
//!   `VillagerGoalPackages.getCorePackage`): first run schedules within 20
//!   ticks, the next run takes the reachable bed and broadcasts EntityEvent
//!   14 (`onPoiAcquisitionEvent`).
use super::edge_cmds_support::*;
use super::edge_wres_misc_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Fixture: an occupied village POI next to the spawn and a player with
/// the Raid Omen it caused; returns the player once the omen is shortened
/// to one second, and an event mark taken before the shortening (the omen
/// can end, and the raid start, while the commands' replies are awaited).
/// Preconditions are verified over the wire.
async fn village_with_omen(b: &Backend, name: &str, rule: bool) -> (Client, usize) {
    let c = b.join(name).await;
    op(b, &c).await;
    idle(b, 10).await;
    if !rule {
        expect_key(b, &c, "gamerule raids false", "commands.gamerule.set").await;
    }
    expect_key(
        b,
        &c,
        "setblock 3 64 3 minecraft:white_bed[facing=south,part=foot]",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &c,
        "setblock 3 64 4 minecraft:white_bed[facing=south,part=head]",
        "commands.setblock.success",
    )
    .await;
    let m = c.mark();
    expect_key(
        b,
        &c,
        "summon minecraft:villager 5.5 64 4.5",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &c, m, 20, "villager AddEntity", |ev| {
        added(ev, "villager").is_some()
    })
    .await;
    let villager = added(&ev, "villager").unwrap();
    wait_events(
        b,
        &c,
        m,
        600,
        "PRECONDITION: villager claims the bed (EntityEvent 14)",
        |ev| entity_events(ev, villager).contains(&14),
    )
    .await;
    let raid_omen = vanilla::mob_effect("raid_omen");
    let me = c.entity();
    let m = c.mark();
    expect_key(
        b,
        &c,
        "effect give @s minecraft:bad_omen 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    wait_events(
        b,
        &c,
        m,
        40,
        "PRECONDITION: Bad Omen in a village turns into Raid Omen",
        |ev| updated_effects(ev, me).contains(&raid_omen),
    )
    .await;
    let mark = c.mark();
    expect_key(
        b,
        &c,
        "effect clear @s minecraft:raid_omen",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    expect_key(
        b,
        &c,
        "effect give @s minecraft:raid_omen 1 0",
        "commands.effect.give.success.single",
    )
    .await;
    (c, mark)
}

/// VANILLA: module docs (Raid Omen → `createOrExtendRaid`, `Raid` boss
///   bar, `Raids.tick` rule check).
/// EXPECT: rule true: once the Raid Omen ends, the player gets one
///   BossEvent ADD named `event.minecraft.raid` with progress 0.0, color 2,
///   overlay 2, flags 0; after `gamerule raids false` the same bar is
///   REMOVEd.
/// DETECTS: raids that never start, a wrong boss bar, a rule switch that
///   leaves the running raid alive.
async fn raids_rule_true(b: &Backend) {
    let (c, m) = village_with_omen(b, "Raider1", true).await;
    let ev = wait_events(b, &c, m, 200, "raid boss bar ADD", |ev| {
        boss_events(ev).iter().any(|e| e.1 == 0)
    })
    .await;
    let adds: Vec<_> = boss_events(&ev).into_iter().filter(|e| e.1 == 0).collect();
    assert_eq!(adds.len(), 1, "one raid bar:\n{}", fmt_events(&ev));
    let a = &adds[0];
    assert_eq!(
        (a.2.as_deref(), a.3, a.4, a.5, a.6),
        (
            Some("event.minecraft.raid"),
            Some(0.0),
            Some(2),
            Some(2),
            Some(0)
        ),
        "raid bar ADD (name, progress, color RED, overlay NOTCHED_10, flags)"
    );
    let id = a.0;
    let m = c.mark();
    expect_key(b, &c, "gamerule raids false", "commands.gamerule.set").await;
    wait_events(
        b,
        &c,
        m,
        20,
        "raid bar REMOVE after the rule turns off",
        |ev| boss_events(ev).iter().any(|e| e.0 == id && e.1 == 1),
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: module docs (`createOrExtendRaid` returns null with the rule
///   false; the Raid Omen still ends).
/// EXPECT: rule false: the 1-second Raid Omen ends (its RemoveMobEffect,
///   after the one of the `effect clear`) and no BossEvent arrives by 60
///   ticks later.
/// DETECTS: raids started although the rule is off.
async fn raids_rule_false(b: &Backend) {
    let (c, m) = village_with_omen(b, "Raider0", false).await;
    let raid_omen = vanilla::mob_effect("raid_omen");
    let me = c.entity();
    wait_events(b, &c, m, 100, "Raid Omen ends", |ev| {
        // The clear removes it once; the 1-second omen ends with a second removal.
        removed_effects(ev, me)
            .iter()
            .filter(|&&e| e == raid_omen)
            .count()
            >= 2
    })
    .await;
    idle(b, 60).await;
    let ev = c.events_since(m);
    assert!(
        boss_events(&ev).is_empty(),
        "raids=false: no raid bar:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual_with! {
    raids_true_starts_a_raid_and_switching_off_stops_it => raids_rule_true() [StockOptions::default()];
    raids_false_starts_no_raid => raids_rule_false() [StockOptions::default()];
}
