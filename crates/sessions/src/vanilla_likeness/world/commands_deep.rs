use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

fn event_mentions(e: &Event, needle: &str) -> bool {
    match &e.pkt {
        Cb::SystemChat { text, .. } => text.plain().contains(needle),
        Cb::Other { id, .. } if *id == cb::PLAYER_CHAT || *id == cb::DISGUISED_CHAT => {
            e.raw.windows(needle.len()).any(|w| w == needle.as_bytes())
        }
        _ => false,
    }
}

fn latest_clock_ticks(ev: &[Event]) -> Option<i64> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    })
}

/// VANILLA: `WorldCoordinates.parseDouble` (`WorldCoordinates.java:65`,
/// `WorldCoordinate.java:14-37`) adds `~offset` to `sender.getPosition()`
/// without center-offsetting relative coordinates.
/// EXPECT: op player at `[4.5, 64.0, 5.5]` running `/tp @s ~2 ~0 ~-1` is
///   teleported to `[6.5, 64.0, 4.5]`.
/// DETECTS: ignored tilde offsets, forced `+0.5` centering on relative coords,
///   or wrong axis sign.
#[tokio::test(start_paused = true)]
async fn tp_relative_tilde_coordinates() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("TildeOp").await;
    s.grant_operator(&a).await;
    send_move(&a, [4.5, 64.0, 5.5], true);
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::chat_command("tp @s ~2 ~0 ~-1"));
    s.until(&a, 10, "relative teleport received", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;

    let pos = a.position();
    assert!(
        (pos[0] - 6.5).abs() < 1e-4 && (pos[1] - 64.0).abs() < 1e-4 && (pos[2] - 4.5).abs() < 1e-4,
        "expected [6.5, 64.0, 4.5] after ~2 ~0 ~-1, got {pos:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `LocalCoordinates.apply` (`LocalCoordinates.java:21-33`) transforms
/// `(left, up, forwards)` using player `(yaw, pitch)`: at `yaw = -90.0` (east,
/// `+X`) and `pitch = 0.0`, `forwards = (+1, 0, 0)` so `^0 ^0 ^2` moves `+2.0`
/// along `+X`.
/// EXPECT: op player at `[1.5, 64.0, 1.5]` facing `yaw = -90.0, pitch = 0.0`
///   running `/tp @s ^0 ^0 ^2` is teleported to `[3.5, 64.0, 1.5]`.
/// DETECTS: caret coordinates treated as world XYZ or rotated with wrong trig sign.
#[tokio::test(start_paused = true)]
async fn tp_local_caret_coordinates_relative_to_yaw() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("CaretOp").await;
    s.grant_operator(&a).await;
    a.send_all(vec![
        out::move_pos_rot([1.5, 64.0, 1.5], -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(2).await;

    let mark = a.mark();
    a.send(out::chat_command("tp @s ^0 ^0 ^2"));
    s.until(&a, 10, "local caret teleport received", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;

    let pos = a.position();
    assert!(
        (pos[0] - 3.5).abs() < 1e-3 && (pos[1] - 64.0).abs() < 1e-3 && (pos[2] - 1.5).abs() < 1e-3,
        "expected [3.5, 64.0, 1.5] after ^0 ^0 ^2 at yaw=-90, got {pos:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `EntitySelectorParser` (`EntitySelectorParser.java`) `@p[distance=..10]`
/// selects the nearest player within 10 blocks of `source.getPosition()`;
/// `WorldCoordinate.parseDouble(reader, true)` (`WorldCoordinate.java:32-34`)
/// centers integer X/Z coordinates to `+0.5` (`5 64 5` -> `5.5, 64.0, 5.5`).
/// EXPECT: `tp @p[distance=..10] 5 64 5` teleports `Near` (within 10 blocks)
///   to `[5.5, 64.0, 5.5]` while `Far` (at `x=20.5`) does not move.
/// DETECTS: ignored `distance=..10` filter, wrong nearest-player tie-break, or
///   missing integer X/Z `+0.5` block centering.
/// LIMITS: runs from the console (`Server::console`), whose source position
///   is `Vec3.atLowerCornerOf(getRespawnData().pos())`
///   (`MinecraftServer.createCommandSourceStack`). An operator player could
///   not issue it, because `@p` would select the sender itself.
#[tokio::test(start_paused = true)]
async fn tp_nearest_player_selector_with_distance_bound() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let near = s.join("Near").await;
    let far = s.join("Far").await;
    send_move(&near, [1.5, 64.0, 0.5], true);
    let mut x = far.position()[0];
    while x < 20.5 {
        x = (x + 4.0).min(20.5);
        send_move(&far, [x, 64.0, 0.5], true);
        s.tick(1).await;
    }
    s.tick(1).await;

    let mark_near = near.mark();
    let mark_far = far.mark();
    s.console("tp @p[distance=..10] 5 64 5").await;
    s.until(&near, 10, "Near teleported", |st| {
        st.events[mark_near..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    s.tick(2).await;

    let npos = near.position();
    assert!(
        (npos[0] - 5.5).abs() < 1e-4
            && (npos[1] - 64.0).abs() < 1e-4
            && (npos[2] - 5.5).abs() < 1e-4,
        "expected Near at [5.5, 64.0, 5.5], got {npos:?}"
    );
    assert!(
        !far.events_since(mark_far)
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "Far outside distance=..10 must not be teleported"
    );
    near.assert_healthy();
    far.assert_healthy();
}

/// VANILLA: `EntitySelectorOptions` `type=cow` + `limit=1` selects at most 1
/// matching entity for `KillCommand` (`KillCommand.java:33-45`).
/// EXPECT: with two cows spawned, `kill @e[type=cow,limit=1]` removes exactly
///   one cow and leaves the second cow alive.
/// DETECTS: `limit=1` ignored or `type=` selector killing non-matching/all entities.
/// PATH: operator `Herder` sends the command (`type=cow` excludes the sender);
///   `KillCommand` replies `commands.kill.success.single` for one target.
#[tokio::test(start_paused = true)]
async fn kill_entity_type_selector_with_limit_one_removes_single_cow() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Herder").await;
    s.grant_operator(&a).await;
    let c1 = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    let c2 = s.fixture_mob("cow", [3.5, 64.0, 0.5]).await;
    s.until(&a, 10, "both cows paired", |st| {
        st.entities.contains_key(&c1) && st.entities.contains_key(&c2)
    })
    .await;

    s.command_feedback(
        &a,
        "kill @e[type=cow,limit=1]",
        "commands.kill.success.single[",
        5,
    )
    .await;
    s.tick(25).await;

    let st = a.st();
    let alive =
        usize::from(st.entities.contains_key(&c1)) + usize::from(st.entities.contains_key(&c2));
    assert_eq!(
        alive,
        1,
        "kill @e[type=cow,limit=1] must remove exactly 1 of 2 cows (c1={}, c2={})",
        st.entities.contains_key(&c1),
        st.entities.contains_key(&c2)
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `GiveCommand` (`GiveCommand.java:35, 47-93`): `give <player> diamond 5`
/// adds 5 diamonds and updates inventory; an unknown item fails parsing with
/// `ItemParser.ERROR_UNKNOWN_ITEM` (`argument.item.id.invalid`,
/// `commands/arguments/item/ItemParser.java:36-37`); a count exceeding
/// `maxStackSize * MAX_ALLOWED_ITEMSTACKS` (`64 * 100 = 6400`) throws
/// `commands.give.failed.toomanyitems` without modifying inventory.
/// PATH: operator `Getter` sends each command. Parse failures reach it via
///   `Commands.finishParsing` and execution failures via
///   `CommandSourceStack.handleError`, both as `sendFailure` SystemChat.
/// EXPECT: `give Getter diamond 5` replies `commands.give.success.single` and
///   puts 5 diamonds in slot 36; the unknown item replies
///   `argument.item.id.invalid` and count `6401` replies
///   `commands.give.failed.toomanyitems`, both leaving inventory unchanged.
/// DETECTS: missing `/give`, silent invalid item acceptance, or unbounded stack overflow.
/// LIMITS: assumes slot 36 is the first empty slot for the given stack.
#[tokio::test(start_paused = true)]
async fn give_command_adds_items_and_rejects_invalid_and_overflow() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Getter").await;
    s.grant_operator(&a).await;

    s.command_feedback(
        &a,
        "give Getter diamond 5",
        "commands.give.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    let slot36 = a.st().inventory[36].clone();
    assert_eq!((slot36.name(), slot36.count), ("diamond", 5));

    s.command_feedback(
        &a,
        "give Getter nonexistent_item_xyz 1",
        "argument.item.id.invalid[",
        5,
    )
    .await;
    s.command_feedback(
        &a,
        "give Getter diamond 6401",
        "commands.give.failed.toomanyitems[",
        5,
    )
    .await;
    s.tick(2).await;
    let slot36_after = a.st().inventory[36].clone();
    assert_eq!((slot36_after.name(), slot36_after.count), ("diamond", 5));
    a.assert_healthy();
}

/// VANILLA: `ClearInventoryCommands` (`ClearInventoryCommands.java:68-88`):
/// `clear <targets> <item> <maxCount>` removes up to `maxCount` matching items;
/// omitting `maxCount` clears all matching items; clearing 0 items throws
/// `clear.failed.single` (`ClearInventoryCommands.java:24-25, 41`).
/// PATH: operator `Clearer` sends each command; the failure arrives through
///   `CommandSourceStack.handleError` -> `sendFailure`.
/// EXPECT: starting with 10 `stone`, `clear Clearer stone 2` replies
///   `commands.clear.success.single` and leaves 8; `clear Clearer stone`
///   leaves 0; a subsequent `clear Clearer stone` replies `clear.failed.single`.
/// DETECTS: full-stack wipe when `maxCount` is specified or failing to error on 0 cleared.
#[tokio::test(start_paused = true)]
async fn clear_command_partial_count_and_full_clear() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Clearer").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(&a, &[(36, "stone", 10)]).await;

    s.command_feedback(
        &a,
        "clear Clearer stone 2",
        "commands.clear.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    let slot36 = a.st().inventory[36].clone();
    assert_eq!(
        (slot36.name(), slot36.count),
        ("stone", 8),
        "partial clear of 2 must leave 8"
    );

    s.command_feedback(
        &a,
        "clear Clearer stone",
        "commands.clear.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    assert!(
        a.st().inventory[36].is_empty(),
        "full clear must empty stone"
    );

    s.command_feedback(&a, "clear Clearer stone", "clear.failed.single[", 5)
        .await;
    a.assert_healthy();
}

/// VANILLA: `EffectCommands` (`EffectCommands.java:74-126`):
/// `effect give <targets> speed 10 1` applies `MobEffectInstance(speed, 10 * 20 = 200, amp = 1)`
/// and sends `ClientboundUpdateMobEffectPacket`; `effect clear <targets> speed`
/// sends `ClientboundRemoveMobEffectPacket`.
/// PATH: operator `Runner` sends both commands; replies are
///   `commands.effect.give.success.single` and
///   `commands.effect.clear.specific.success.single`.
/// EXPECT: `speed` effect (`amplifier=1, duration=200`) appears on client, then
///   clears cleanly on `/effect clear`.
/// DETECTS: seconds/ticks confusion (10 ticks instead of 200), amplifier off-by-one,
///   or missing effect removal packet.
#[tokio::test(start_paused = true)]
async fn effect_give_and_clear_updates_mob_effects() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Runner").await;
    s.grant_operator(&a).await;
    let speed = vanilla::mob_effect("speed");

    s.command_feedback(
        &a,
        "effect give Runner speed 10 1",
        "commands.effect.give.success.single[",
        5,
    )
    .await;
    s.until(&a, 6, "speed effect applied", |st| {
        st.effects.contains_key(&speed)
    })
    .await;
    let (amp, dur, _) = a.st().effects[&speed];
    assert_eq!(amp, 1, "amplifier must be 1");
    assert!(
        (195..=200).contains(&dur),
        "10s must be 200 ticks, got {dur}"
    );

    s.command_feedback(
        &a,
        "effect clear Runner speed",
        "commands.effect.clear.specific.success.single[",
        5,
    )
    .await;
    s.until(&a, 6, "speed effect removed", |st| {
        !st.effects.contains_key(&speed)
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `TimeCommand` (`TimeCommand.java:79-101, 177-187`):
/// `time add 1000` advances `ServerClockManager` total ticks by `+1000`, and
/// `time query time` / `time query minecraft:day` query clock/timeline ticks.
/// EXPECT: `time add 1000` increases the overworld clock by >= 1000 ticks as
///   observed in a joining observer's `SetTime`, and `time query time` succeeds.
/// DETECTS: `/time add` ignored or failing to sync updated clock to clients.
/// PATH: operator `ClockBefore` sends both commands; `TimeCommand.addTime`
///   replies `commands.time.set.absolute` and `queryTime` replies
///   `commands.time.query.absolute` (`TimeCommand.java:125-130, 177-184`).
#[tokio::test(start_paused = true)]
async fn time_add_and_query_advances_world_clock() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let before = s.join("ClockBefore").await;
    s.grant_operator(&before).await;
    let t0 = latest_clock_ticks(&before.events_since(0)).expect("initial SetTime clock");

    s.command_feedback(&before, "time add 1000", "commands.time.set.absolute[", 5)
        .await;
    s.command_feedback(
        &before,
        "time query time",
        "commands.time.query.absolute[",
        5,
    )
    .await;
    s.tick(1).await;

    let after = s.join("ClockAfter").await;
    let t1 = latest_clock_ticks(&after.events_since(0)).expect("SetTime clock after add");
    assert!(
        t1 >= t0 + 1000,
        "time add 1000 must advance clock by >= 1000 ticks (t0={t0}, t1={t1})"
    );
    before.assert_healthy();
    after.assert_healthy();
}

/// VANILLA: `SetBlockCommand` (`SetBlockCommand.java:46-78`) places the block
/// state at `(x, y, z)` and sends `BlockUpdate` to tracking players.
/// EXPECT: `setblock 2 64 0 gold_block` updates `[2, 64, 0]` to `gold_block`.
/// DETECTS: `/setblock` coordinate parsing errors or missing block replication.
/// PATH: operator `Architect` sends the command; reply `commands.setblock.success`.
#[tokio::test(start_paused = true)]
async fn setblock_places_gold_block_at_exact_coords() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Architect").await;
    s.grant_operator(&a).await;

    s.command_feedback(
        &a,
        "setblock 2 64 0 gold_block",
        "commands.setblock.success[",
        5,
    )
    .await;
    s.until(&a, 8, "gold_block synced", |st| {
        st.block([2, 64, 0]) == Some(vanilla::default_state("gold_block"))
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `FillCommand` (`FillCommand.java:84-150`) iterates inclusive
/// `BoundingBox.fromCorners(from, to)` and sets every block inside to `target`.
/// EXPECT: `fill 1 64 1 3 65 2 stone` sets all 12 coordinates `(1..=3, 64..=65, 1..=2)`
///   to `stone`, leaving `[4, 64, 1]` air.
/// DETECTS: exclusive upper bounds in `/fill` or missing multi-block replication.
/// PATH: operator `Mason` sends the command; reply `commands.fill.success`.
#[tokio::test(start_paused = true)]
async fn fill_replaces_box_region_with_stone() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Mason").await;
    s.grant_operator(&a).await;
    let stone = vanilla::default_state("stone");

    s.command_feedback(&a, "fill 1 64 1 3 65 2 stone", "commands.fill.success[", 5)
        .await;
    s.until(&a, 8, "fill corner updated", |st| {
        st.block([3, 65, 2]) == Some(stone)
    })
    .await;

    let st = a.st();
    for x in 1..=3 {
        for y in 64..=65 {
            for z in 1..=2 {
                assert_eq!(
                    st.block([x, y, z]),
                    Some(stone),
                    "filled cell [{x},{y},{z}]"
                );
            }
        }
    }
    assert_eq!(
        st.block([4, 64, 1]),
        Some(0),
        "cell outside fill box must stay air"
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `SummonCommand` (`SummonCommand.java:50-92`) spawns the requested
/// entity at `pos` (`~ ~ ~` resolves from `source.getPosition()`), and
/// `KillCommand` (`KillCommand.java:33-45`) with `@e[type=pig]` removes it.
/// EXPECT: `summon pig ~ ~ ~` emits `AddEntity(pig)`, and `kill @e[type=pig]`
///   removes that entity via `RemoveEntities`.
/// DETECTS: missing `/summon` or `@e[type=pig]` selector failure.
/// PATH: operator `Rancher` sends both commands, so `~ ~ ~` is its position;
///   replies `commands.summon.success` and `commands.kill.success.single`.
#[tokio::test(start_paused = true)]
async fn summon_pig_at_relative_coords_and_kill_by_type_selector() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Rancher").await;
    s.grant_operator(&a).await;
    let pig_kind = vanilla::entity_type("pig");

    s.command_feedback(&a, "summon pig ~ ~ ~", "commands.summon.success[", 5)
        .await;
    s.until(&a, 8, "pig summoned", |st| {
        st.entities.values().any(|e| e.kind == pig_kind)
    })
    .await;

    s.command_feedback(&a, "kill @e[type=pig]", "commands.kill.success.single[", 5)
        .await;
    s.until(&a, 25, "pig killed and removed", |st| {
        !st.entities.values().any(|e| e.kind == pig_kind)
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `ExperienceCommand` (`ExperienceCommand.java:60-72, 51-58`):
/// `xp add <player> 10 points` delegates to `Player.giveExperiencePoints(10)`,
/// crossing level 0->1 at 7 XP (`level=1, total=10, progress=3/9`); `xp query
/// <player> levels` returns the player's current level.
/// EXPECT: `xp add ExpPlayer 10 points` emits `Experience { level: 1, total: 10,
///   progress ≈ 1/3 }` and `xp query ExpPlayer levels` succeeds.
/// DETECTS: broken `/xp` alias, wrong XP formula, or missing `SetExperience` sync.
/// PATH: operator `ExpPlayer` sends both commands; replies
///   `commands.experience.add.points.success.single` and
///   `commands.experience.query.levels` (`ExperienceCommand.java:89-130`).
#[tokio::test(start_paused = true)]
async fn xp_add_points_and_query_levels() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ExpPlayer").await;
    s.grant_operator(&a).await;
    let mark = a.mark();

    s.command_feedback(
        &a,
        "xp add ExpPlayer 10 points",
        "commands.experience.add.points.success.single[",
        5,
    )
    .await;
    s.until(&a, 8, "SetExperience received", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { total: 10, .. }))
    })
    .await;

    let xp = a
        .events_since(mark)
        .into_iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience {
                progress,
                level,
                total,
            } => Some((progress, level, total)),
            _ => None,
        })
        .unwrap();
    assert_eq!(xp.1, 1, "10 XP must be level 1");
    assert_eq!(xp.2, 10, "total XP must be 10");
    assert!(
        (xp.0 - (3.0f32 / 9.0f32)).abs() < 1e-4,
        "progress must be 3/9, got {}",
        xp.0
    );

    s.command_feedback(
        &a,
        "xp query ExpPlayer levels",
        "commands.experience.query.levels[",
        5,
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `DifficultyCommand` (`DifficultyCommand.java:44-56`) sets
/// `Difficulty.PEACEFUL` (`0`, broadcasting `ChangeDifficulty(0, locked)`).
/// `Mob.checkDespawn` (`Mob.java:755`) discards `!isAllowedInPeaceful()` mobs
/// (`zombie`) on Peaceful, and `SummonCommand.createEntity` (`SummonCommand.java:55`)
/// throws `commands.summon.failed.peaceful` for hostile mobs.
/// EXPECT: `difficulty peaceful` emits `ChangeDifficulty(0)`, removes existing
///   `zombie`, and rejects `summon zombie 2 64 0`.
/// DETECTS: zombies lingering in Peaceful or summon bypassing Peaceful check.
/// PATH: operator `Peacekeeper` sends both commands; replies
///   `commands.difficulty.success` and `commands.summon.failed.peaceful`.
#[tokio::test(start_paused = true)]
async fn difficulty_peaceful_despawns_zombie_and_rejects_hostile_summon() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Peacekeeper").await;
    s.grant_operator(&a).await;
    let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    s.until(&a, 10, "zombie paired", |st| st.entities.contains_key(&zid))
        .await;

    let mark = a.mark();
    s.command_feedback(&a, "difficulty peaceful", "commands.difficulty.success[", 5)
        .await;
    s.until(&a, 10, "zombie despawned in peaceful", |st| {
        !st.entities.contains_key(&zid)
    })
    .await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| e.id == cb::CHANGE_DIFFICULTY && e.raw.first().copied() == Some(0)),
        "expected ChangeDifficulty PEACEFUL(0):\n{}",
        fmt_events(&ev)
    );
    s.command_feedback(
        &a,
        "summon zombie 2 64 0",
        "commands.summon.failed.peaceful",
        5,
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `SetSpawnCommand` (`SetSpawnCommand.java:48-66`) sets
/// `ServerPlayer.RespawnConfig` (`forced = true`) to the target `BlockPos`.
/// EXPECT: `spawnpoint Respawner 8 64 8` causes death + `PERFORM_RESPAWN` to
///   teleport the player near `[8.5, 64.0, 8.5]`.
/// DETECTS: ignored `/spawnpoint` or resetting respawn back to world spawn.
/// PATH: operator `Respawner` sends the command; reply
///   `commands.spawnpoint.success.single`.
#[tokio::test(start_paused = true)]
async fn spawnpoint_sets_player_respawn_location() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Respawner").await;
    s.grant_operator(&a).await;

    s.command_feedback(
        &a,
        "spawnpoint Respawner 8 64 8",
        "commands.spawnpoint.success.single[",
        5,
    )
    .await;
    s.tick(1).await;

    // Kill via fall damage.
    let mut y = a.position()[1];
    while y < 92.0 {
        y = (y + 4.0).min(92.0);
        send_move(&a, [0.5, y, 0.5], false);
        s.tick(1).await;
    }
    while y > 64.0 {
        y = (y - 2.0).max(64.0);
        send_move(&a, [0.5, y, 0.5], y <= 64.0);
        s.tick(1).await;
    }
    s.until(&a, 12, "player died", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;

    let mark = a.mark();
    a.send(out::client_command(0)); // PERFORM_RESPAWN
    s.until(&a, 20, "respawn teleport", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    let pos = a.position();
    assert!(
        (pos[0] - 8.5).abs() <= 1.5 && (pos[2] - 8.5).abs() <= 1.5,
        "expected respawn near [8.5, 64.0, 8.5], got {pos:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `MsgCommand` (`MsgCommand.java:22-58`) registers `/msg` without a
/// permission requirement (`LEVEL_ALL`) and sends `MSG_COMMAND_OUTGOING` only
/// to `source` and `MSG_COMMAND_INCOMING` only to `targets`.
/// EXPECT: non-op `Alice` sending `/msg Bob secret_whisper_42` delivers the
///   message to `Bob`, while third player `Charlie` never receives it.
/// DETECTS: whisper leaking to non-recipient bystanders or gating `/msg` behind op.
#[tokio::test(start_paused = true)]
async fn msg_whisper_is_delivered_to_recipient_without_leaking_to_observer() {
    let s = Server::start(Spec::survival()).await;
    let alice = s.join("Alice").await;
    let bob = s.join("Bob").await;
    let charlie = s.join("Charlie").await;
    let mark_b = bob.mark();
    let mark_c = charlie.mark();

    alice.send(out::chat_command("msg Bob secret_whisper_42"));
    s.tick(3).await;

    let ev_b = bob.events_since(mark_b);
    let ev_c = charlie.events_since(mark_c);
    assert!(
        ev_b.iter().any(|e| event_mentions(e, "secret_whisper_42")),
        "recipient Bob must receive /msg whisper:\n{}",
        fmt_events(&ev_b)
    );
    assert!(
        !ev_c.iter().any(|e| event_mentions(e, "secret_whisper_42")),
        "bystander Charlie must NOT receive private whisper:\n{}",
        fmt_events(&ev_c)
    );
    alice.assert_healthy();
    bob.assert_healthy();
    charlie.assert_healthy();
}
