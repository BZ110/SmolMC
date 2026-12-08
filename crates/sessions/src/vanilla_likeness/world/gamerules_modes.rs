use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

fn item_spawns(ev: &[Event]) -> Vec<(i32, Option<(String, i32)>)> {
    let item_kind = vanilla::entity_type("item");
    let mut out_vec = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = e.pkt
            && kind == item_kind
        {
            let stack = ev.iter().find_map(|m| match &m.pkt {
                Cb::EntityData { id: mid, values } if *mid == id => {
                    values.iter().find_map(|(idx, val)| match val {
                        MetaValue::Stack(st) if *idx == 8 => Some((st.name().to_owned(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            });
            out_vec.push((id, stack));
        }
    }
    out_vec
}

fn latest_clock_ticks(ev: &[Event]) -> Option<i64> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    })
}

async fn kill_by_fall(s: &Server, a: &Client) {
    let pos = a.position();
    let mut y = pos[1];
    while y < 92.0 {
        y = (y + 4.0).min(92.0);
        send_move(a, [pos[0], y, pos[2]], false);
        s.tick(1).await;
    }
    while y > 64.0 {
        y = (y - 2.0).max(64.0);
        send_move(a, [pos[0], y, pos[2]], y <= 64.0);
        s.tick(1).await;
    }
    s.until(a, 12, "player died from fall", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;
}

/// VANILLA: `ServerPlayerGameMode.handleBlockBreakAction` (`ServerPlayerGameMode.java:202`):
/// `if (this.player.getAbilities().instabuild) { this.destroyAndAck(pos, ...); }`
/// breaks any block in 1 packet, `Player.preventsBlockDrops()` (`Player.java:1286`)
/// suppresses block drops, and `ServerPlayerGameMode.useItemOn` (`line 444`)
/// restores `itemStack.setCount(count)` when `player.hasInfiniteMaterials()`.
/// `GameType.CREATIVE.updatePlayerAbilities` (`GameType.java:68-71`) sets
/// `invulnerable(1) | mayfly(4) | instabuild(8)`.
/// EXPECT: Creative breaks `stone` on `START_DESTROY_BLOCK` with 0 item drops,
///   places `stone` without decrementing stack count, and receives creative
///   abilities + `GameEvent(CHANGE_GAME_MODE=3, 1.0)`.
/// DETECTS: creative mining delay, block drops in creative, consumed stacks on
///   placement, or missing creative ability flags.
#[tokio::test(start_paused = true)]
async fn creative_instant_breaks_stone_with_zero_drops_and_infinite_block_placement() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Creator").await;
    s.fixture_inventory(&a, &[(36, "stone", 1)]).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.tick(1).await;

    let mark_mode = a.mark();
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    let mode_ev = a.events_since(mark_mode);
    assert!(
        mode_ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent { event: 3, param } if (param - 1.0).abs() < 1e-6
        )),
        "expected GameEvent(CHANGE_GAME_MODE=3, 1.0):\n{}",
        fmt_events(&mode_ev)
    );
    assert!(
        mode_ev.iter().any(|e| matches!(
            e.pkt,
            Cb::PlayerAbilities { flags, .. } if (flags & 0b1101) == 0b1101
        )),
        "creative must set invulnerable(1)|mayfly(4)|instabuild(8):\n{}",
        fmt_events(&mode_ev)
    );

    let mark_break = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(0),
        "creative must insta-break stone"
    );
    assert!(
        item_spawns(&a.events_since(mark_break)).is_empty(),
        "creative break must produce zero item drops:\n{}",
        fmt_events(&a.events_since(mark_break))
    );

    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(vanilla::default_state("stone")),
        "creative must place stone"
    );
    let slot36 = a.st().inventory[36].clone();
    assert_eq!(
        (slot36.name(), slot36.count),
        ("stone", 1),
        "creative placement must not consume stack"
    );
    a.assert_healthy();
}

/// VANILLA: `ToolMaterial.applySwordProperties` (`ToolMaterial.java:47`) sets
/// `canDestroyBlocksInCreative = false` on `DataComponents.TOOL`.
/// `Item.canDestroyBlock` (`Item.java:189-208`) returns `false` when
/// `player.getAbilities().instabuild` and `!tool.canDestroyBlocksInCreative()`,
/// so `ServerPlayerGameMode.destroyBlock` (`line 301`) returns `false` and
/// `destroyAndAck` (`line 292`) resyncs via `ClientboundBlockUpdatePacket`.
/// EXPECT: sending `START_DESTROY_BLOCK` on `stone` while holding `iron_sword`
///   in Creative leaves `stone` intact and emits a `BlockUpdate` resync.
/// DETECTS: swords breaking blocks in Creative mode.
#[tokio::test(start_paused = true)]
async fn creative_sword_cannot_destroy_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SwordCreative").await;
    s.fixture_inventory(&a, &[(36, "iron_sword", 1)]).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    s.settle().await;
    s.tick(2).await;

    let stone = vanilla::default_state("stone");
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(stone),
        "sword must not destroy stone in creative"
    );
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::BlockUpdate { pos: [2, 64, 0], state } if state == stone)),
        "expected BlockUpdate resync for rejected creative sword break:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleSetCreativeModeSlot`
/// (`ServerGamePacketListenerImpl.java:2346`) checks `if (this.player.hasInfiniteMaterials())`.
/// Survival players sending `SetCreativeModeSlot` are silently ignored; once
/// switched to Creative, `SetCreativeModeSlot` sets valid slots `1..=45`.
/// EXPECT: `SetCreativeModeSlot(36, diamond x16)` leaves slot 36 empty in
///   Survival, then succeeds after switching to Creative.
/// DETECTS: privilege escalation allowing Survival item spawning via creative slot packets.
#[tokio::test(start_paused = true)]
async fn creative_set_slot_sets_in_creative_and_is_ignored_in_survival() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SlotTest").await;
    let diamond = vanilla::item_id("diamond");

    a.send(out::creative_slot(36, Some((diamond, 16))));
    s.tick(3).await;
    s.push_inventory(&a).await;
    assert!(
        a.st().inventory[36].is_empty(),
        "SetCreativeModeSlot must be ignored in survival: {:?}",
        a.st().inventory[36]
    );

    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    a.send(out::creative_slot(36, Some((diamond, 16))));
    s.tick(3).await;
    s.push_inventory(&a).await;
    let slot36 = a.st().inventory[36].clone();
    assert_eq!(
        (slot36.name(), slot36.count),
        ("diamond", 16),
        "SetCreativeModeSlot must work in creative"
    );
    a.assert_healthy();
}

/// VANILLA: `Entity.checkBelowWorld` (`Entity.java:631`) calls `onBelowWorld()`
/// when `getY() < level.getMinY() - 64` (`-64 - 64 = -128.0`), dealing `4.0F`
/// `fellOutOfWorld` damage (`LivingEntity.java:2319`), which carries
/// `DamageTypeTags.BYPASSES_INVULNERABILITY` and thus kills Creative players
/// (`Player.hurtServer`, `Player.java:681`).
/// EXPECT: moving a Creative player in `Spec::void()` below `y = -128` reduces
///   health to `0.0`.
/// DETECTS: Creative players immune to void kill or wrong void Y threshold.
#[tokio::test(start_paused = true)]
async fn creative_takes_void_damage_and_dies_below_world() {
    let s = Server::start(Spec::void()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("VoidDive").await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;

    let mut y = a.position()[1];
    while y > -130.0 {
        y = (y - 8.0).max(-130.0);
        send_move(&a, [0.5, y, 0.5], false);
        s.tick(1).await;
    }
    s.until(
        &a,
        80,
        "creative player killed by void below y=-128",
        |st| st.health.is_some_and(|h| h.0 <= 0.0),
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `GameType.ADVENTURE` (`GameType.java:84, 88`) sets
/// `isBlockPlacingRestricted() = true` (`abilities.mayBuild = false`).
/// `Player.blockActionRestricted` (`Player.java:195-206`) rejects breaking
/// unless mainhand has `can_break`, and `ServerPlayerGameMode.handleBlockBreakAction`
/// (`line 208`) sends `ClientboundBlockUpdatePacket` to resync. Placement
/// without `can_place_on` is likewise rejected without consuming the item.
/// EXPECT: in Adventure (`game_mode=2`), mining `stone` emits `BlockUpdate`
///   and leaves `stone` intact; placing `stone` leaves air and preserves count 5.
/// DETECTS: Adventure players breaking or placing blocks without predicates.
#[tokio::test(start_paused = true)]
async fn adventure_rejects_block_break_and_placement_with_resync() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Adventurer").await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1), (37, "stone", 5)])
        .await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.fixture_game_mode(&a, 2).await;
    s.tick(1).await;

    let stone = vanilla::default_state("stone");
    let mark = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    s.settle().await;
    s.tick(4).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(stone),
        "adventure cannot break stone"
    );
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::BlockUpdate { pos: [2, 64, 0], state } if state == stone)),
        "adventure break rejection must send BlockUpdate resync:\n{}",
        fmt_events(&ev)
    );

    a.send(out::set_carried_item(1));
    s.settle().await;
    a.send(out::use_item_on(
        0,
        [3, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        3,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([3, 64, 0]),
        Some(0),
        "adventure cannot place stone"
    );
    let slot37 = a.st().inventory[37].clone();
    assert_eq!(
        (slot37.name(), slot37.count),
        ("stone", 5),
        "stone count unchanged"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.useItemOn` (`line 425`) allows `state.useItemOn`
/// (opening containers) in Adventure mode, and `ServerGamePacketListenerImpl.handleAttack`
/// (`line 2082`) permits entity attacks whenever `!player.isSpectator()`.
/// EXPECT: in Adventure (`game_mode=2`), right-clicking a `chest` opens
///   `generic_9x3` and attacking a nearby `cow` emits `DamageEvent`/`HurtAnimation`.
/// DETECTS: overly broad Adventure restrictions blocking chests or combat.
#[tokio::test(start_paused = true)]
async fn adventure_allows_chest_interaction_and_attacking_mobs() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Hero").await;
    s.fixture_inventory(&a, &[(36, "chest", 1)]).await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        0,
    ));
    s.until(&a, 8, "chest placed before adventure switch", |st| {
        st.block([2, 64, 0])
            .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
    })
    .await;
    s.fixture_inventory(&a, &[]).await;
    let cow_id = s.fixture_mob("cow", [0.5, 64.0, 2.5]).await;
    s.fixture_game_mode(&a, 2).await;
    s.tick(2).await;

    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    s.until(&a, 8, "chest opens in adventure mode", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
    })
    .await;
    let win = a.st().window.unwrap().0;
    a.send(out::container_close(win));
    s.settle().await;

    let mark = a.mark();
    a.send(out::attack(cow_id));
    s.settle().await;
    s.tick(2).await;
    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::HurtAnimation { id, .. } | Cb::DamageEvent { id, .. } if id == cow_id
        )),
        "expected cow damage/hurt in adventure mode:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerPlayer.setGameMode(SPECTATOR)` (`ServerPlayer.java:1951`) sends
/// `ClientboundGameEventPacket(CHANGE_GAME_MODE=3, 3.0F)`.
/// `GameType.SPECTATOR.updatePlayerAbilities` (`GameType.java:72-76`) sets
/// `invulnerable(1) | flying(2) | mayfly(4)` (`flags == 7`, `instabuild == false`).
/// `handleBlockBreakAction`, `useItem`, `handleAttack`, and `handleContainerClick`
/// (`ServerGamePacketListenerImpl.java:2082, 2247`, `ServerPlayerGameMode.java:343`)
/// all reject Spectator mutations.
/// EXPECT: switching to mode 3 sends `GameEvent(3, 3.0)` and `PlayerAbilities(flags=7)`;
///   mining, placing, attacking, and inventory clicking produce zero mutations.
/// DETECTS: missing spectator abilities/event or spectator griefing bypasses.
#[tokio::test(start_paused = true)]
async fn spectator_abilities_game_event_and_actions_rejected() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Ghost").await;
    s.fixture_inventory(&a, &[(36, "stone", 5)]).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    let cow_id = s.fixture_mob("cow", [0.5, 64.0, 2.5]).await;
    s.tick(1).await;

    let mark_mode = a.mark();
    s.fixture_game_mode(&a, 3).await;
    s.tick(1).await;
    let mode_ev = a.events_since(mark_mode);
    assert!(
        mode_ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent { event: 3, param } if (param - 3.0).abs() < 1e-6
        )),
        "expected GameEvent(CHANGE_GAME_MODE=3, 3.0):\n{}",
        fmt_events(&mode_ev)
    );
    assert!(
        mode_ev
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerAbilities { flags: 7, .. })),
        "expected spectator PlayerAbilities flags=7 (invulnerable|flying|mayfly):\n{}",
        fmt_events(&mode_ev)
    );

    let mark_act = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    a.send(out::use_item_on(
        0,
        [3, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        2,
    ));
    a.send(out::attack(cow_id));
    let inv_state = a.st().inventory_state;
    a.send(out::container_click(
        0,
        inv_state,
        36,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    s.settle().await;
    s.tick(3).await;

    let ev = a.events_since(mark_act);
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(vanilla::default_state("stone"))
    );
    assert_eq!(a.st().block([3, 64, 0]), Some(0));
    assert!(
        !ev.iter().any(|e| matches!(
            e.pkt,
            Cb::HurtAnimation { id, .. } | Cb::DamageEvent { id, .. } if id == cow_id
        )),
        "spectator attack must be ignored:\n{}",
        fmt_events(&ev)
    );
    assert!(
        a.st().cursor.is_empty(),
        "spectator container click must not pick up items"
    );
    let slot36 = a.st().inventory[36].clone();
    assert_eq!((slot36.name(), slot36.count), ("stone", 5));
    a.assert_healthy();
}

/// VANILLA: `GameRules.ADVANCE_TIME` (`advance_time`, `GameRules.java:25`)
/// gates `ServerClockManager.tick()` (`ServerClockManager.java:63`).
/// EXPECT: setting `gamerule advance_time false` freezes the world clock across
///   40 ticks, while setting `advance_time true` advances the clock by ~40 ticks
///   over 40 server ticks.
/// DETECTS: clock advancing when daylight cycle is disabled or failing to resume.
/// PATH: operator `Watch1` sends `/gamerule` (`GameRuleCommand`, gamemaster
///   level), which replies `commands.gamerule.set[<rule>,<value>]`; for
///   `advance_time`, `MinecraftServer.onGameRuleChanged` (2404-2405)
///   broadcasts a full clock sync, so `t1` is read after the freeze.
#[tokio::test(start_paused = true)]
async fn gamerule_advance_time_false_freezes_world_clock() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let w1 = s.join("Watch1").await;
    s.grant_operator(&w1).await;
    s.command_feedback(
        &w1,
        "gamerule advance_time false",
        "commands.gamerule.set[advance_time,false]",
        5,
    )
    .await;
    let t1 = latest_clock_ticks(&w1.events_since(0)).expect("SetTime clock after freezing");

    s.tick(40).await;
    let w2 = s.join("Watch2").await;
    let t2 = latest_clock_ticks(&w2.events_since(0)).expect("clock after 40 frozen ticks");
    assert_eq!(
        t2, t1,
        "clock must remain frozen when advance_time=false (t1={t1}, t2={t2})"
    );

    s.command_feedback(
        &w1,
        "gamerule advance_time true",
        "commands.gamerule.set[advance_time,true]",
        5,
    )
    .await;
    let w3 = s.join("Watch3").await;
    let t3 = latest_clock_ticks(&w3.events_since(0)).expect("clock on resume");
    s.tick(40).await;
    let w4 = s.join("Watch4").await;
    let t4 = latest_clock_ticks(&w4.events_since(0)).expect("clock after 40 active ticks");
    assert!(
        t4 - t3 >= 40,
        "clock must advance >= 40 ticks once advance_time=true (t3={t3}, t4={t4})"
    );
    w1.assert_healthy();
    w2.assert_healthy();
    w3.assert_healthy();
    w4.assert_healthy();
}

/// VANILLA: `GameRules.KEEP_INVENTORY` (`keep_inventory`, `GameRules.java:43`),
/// `Player.dropEquipment` (`Player.java:561`), `Player.getBaseExperienceReward`
/// (`Player.java:1590`), and `ServerPlayer.restoreFrom` (`ServerPlayer.java:1818`):
/// when `keep_inventory` is `true`, death drops no items and respawn preserves
/// both inventory and experience.
/// EXPECT: with `keep_inventory true`, dying and respawning preserves `diamond` x5
///   and level 1 / total 10 XP, with zero dropped item entities.
/// DETECTS: dropping/clearing inventory or resetting XP despite `keep_inventory true`.
/// PATH: operator `Keeper` sets the rule and its own XP with `/gamerule` and
///   `/xp`, each verified by its success feedback.
#[tokio::test(start_paused = true)]
async fn gamerule_keep_inventory_true_preserves_items_and_xp_across_death() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Keeper").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule keep_inventory true",
        "commands.gamerule.set[keep_inventory,true]",
        5,
    )
    .await;
    s.fixture_inventory(&a, &[(36, "diamond", 5)]).await;
    s.command_feedback(
        &a,
        "xp add Keeper 10 points",
        "commands.experience.add.points.success.single[",
        5,
    )
    .await;
    s.tick(2).await;

    let mark = a.mark();
    kill_by_fall(&s, &a).await;
    assert!(
        item_spawns(&a.events_since(mark)).is_empty(),
        "keep_inventory true must not drop items on death"
    );

    a.send(out::client_command(0)); // PERFORM_RESPAWN
    s.until(&a, 20, "respawned", |st| {
        st.health.is_some_and(|h| h.0 >= 20.0)
    })
    .await;
    s.tick(2).await;

    let st = a.st();
    assert_eq!(
        (st.inventory[36].name(), st.inventory[36].count),
        ("diamond", 5),
        "inventory must be preserved on respawn with keep_inventory=true"
    );
    let xp = st.events.iter().rev().find_map(|e| match e.pkt {
        Cb::Experience { level, total, .. } => Some((level, total)),
        _ => None,
    });
    assert_eq!(
        xp,
        Some((1, 10)),
        "XP must be preserved on respawn with keep_inventory=true"
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `Block.dropResources` (`Block.java:422, 434`) checks
/// `level.getGameRules().get(GameRules.BLOCK_DROPS)` (`block_drops`).
/// EXPECT: breaking `stone` with `diamond_pickaxe` drops `cobblestone` when
///   `block_drops true`, and drops 0 items when `block_drops false`.
/// DETECTS: ignoring `block_drops` gamerule on block destruction.
#[tokio::test(start_paused = true)]
async fn gamerule_block_drops_false_suppresses_stone_drop() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Miner").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.fixture_block([3, 64, 0], "stone", &[]).await;
    s.tick(1).await;

    s.command_feedback(
        &a,
        "gamerule block_drops false",
        "commands.gamerule.set[block_drops,false]",
        5,
    )
    .await;
    let m1 = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    s.tick(5).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(a.st().block([2, 64, 0]), Some(0));
    assert!(
        item_spawns(&a.events_since(m1)).is_empty(),
        "block_drops=false must suppress cobblestone drop"
    );

    s.command_feedback(
        &a,
        "gamerule block_drops true",
        "commands.gamerule.set[block_drops,true]",
        5,
    )
    .await;
    let m2 = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [3, 64, 0],
        4,
        3,
    ));
    s.tick(5).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [3, 64, 0],
        4,
        4,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(a.st().block([3, 64, 0]), Some(0));
    let drops = item_spawns(&a.events_since(m2));
    assert!(
        drops
            .iter()
            .any(|(_, st)| st.as_ref().is_some_and(|(n, _)| n == "cobblestone")),
        "block_drops=true must drop cobblestone: {drops:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.shouldDropLoot` (`LivingEntity.java:593`) and
/// `LivingEntity.dropExperience` (`line 1664`) check `GameRules.MOB_DROPS` (`mob_drops`).
/// EXPECT: killing a `cow` with `mob_drops false` spawns 0 `item` entities.
/// DETECTS: mob loot still dropping when `mob_drops` is disabled.
#[tokio::test(start_paused = true)]
async fn gamerule_mob_drops_false_suppresses_cow_loot() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Hunter").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule mob_drops false",
        "commands.gamerule.set[mob_drops,false]",
        5,
    )
    .await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    let cow_id = s.fixture_mob("cow", [2.0, 64.0, 0.5]).await;
    s.tick(1).await;

    let mark = a.mark();
    for _ in 0..4 {
        if !a.st().entities.contains_key(&cow_id) {
            break;
        }
        a.send(out::attack(cow_id));
        s.tick(13).await;
    }
    s.until(&a, 25, "cow died and removed", |st| {
        !st.entities.contains_key(&cow_id)
    })
    .await;
    assert!(
        item_spawns(&a.events_since(mark)).is_empty(),
        "mob_drops=false must suppress cow loot:\n{}",
        fmt_events(&a.events_since(mark))
    );
    a.assert_healthy();
}

/// VANILLA: `Player.isInvulnerableTo` (`Player.java:674`) returns `true` for
/// `DamageTypeTags.IS_FALL` when `!level.getGameRules().get(GameRules.FALL_DAMAGE)`.
/// EXPECT: with `fall_damage false`, dropping 10 blocks leaves health at `20.0`.
/// DETECTS: fall damage applied despite `fall_damage false`.
#[tokio::test(start_paused = true)]
async fn gamerule_fall_damage_false_suppresses_fall_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Feather").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule fall_damage false",
        "commands.gamerule.set[fall_damage,false]",
        5,
    )
    .await;
    s.tick(1).await;

    let pos = a.position();
    for y in [68.0, 72.0, 74.0] {
        send_move(&a, [pos[0], y, pos[2]], false);
        s.tick(1).await;
    }
    for y in (64..=73).rev() {
        send_move(&a, [pos[0], y as f64, pos[2]], y == 64);
        s.tick(1).await;
    }
    s.tick(3).await;
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "fall_damage=false must prevent fall damage"
    );
    a.assert_healthy();
}

/// VANILLA: `Player.isInvulnerableTo` (`Player.java:674`) returns `true` for
/// `DamageTypeTags.IS_FIRE` when `!FIRE_DAMAGE`, and for `DamageTypeTags.IS_DROWNING`
/// when `!DROWNING_DAMAGE`.
/// EXPECT: with `fire_damage false`, standing in `lava` for 15 ticks leaves
///   health `20.0`; with `drowning_damage false`, staying submerged for 340 ticks
///   leaves health `20.0`.
/// DETECTS: fire/lava or drowning damage ignoring their gamerule toggles.
#[tokio::test(start_paused = true)]
async fn gamerule_fire_and_drowning_damage_false_suppress_respective_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Immune").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule fire_damage false",
        "commands.gamerule.set[fire_damage,false]",
        5,
    )
    .await;
    s.command_feedback(
        &a,
        "gamerule drowning_damage false",
        "commands.gamerule.set[drowning_damage,false]",
        5,
    )
    .await;
    s.fixture_block([0, 63, 0], "lava", &[("level", "0")]).await;
    s.tick(2).await;

    send_move(&a, [0.5, 63.0, 0.5], true);
    s.tick(15).await;
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "fire_damage=false must prevent lava damage"
    );

    // Move out of lava onto enclosed water shaft at [2, 61..=63, 0].
    for y in 61..=63 {
        s.fixture_block([2, y, 0], "water", &[("level", "0")]).await;
    }
    send_move(&a, [2.5, 64.0, 0.5], false);
    s.tick(1).await;
    send_move(&a, [2.5, 61.0, 0.5], true);
    s.tick(340).await;
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "drowning_damage=false must prevent drowning damage after air runs out"
    );
    a.assert_healthy();
}

/// VANILLA: `FoodData.tick` (`FoodData.java:48-65`) gates both fast saturation
/// regeneration (`tickTimer >= 10`) and slow food regeneration (`tickTimer >= 80`)
/// on `level.getGameRules().get(GameRules.NATURAL_HEALTH_REGENERATION)`.
/// EXPECT: with `natural_health_regeneration false`, a player at `health=10.0`,
///   `food=20`, `saturation=5.0` does not heal over 40 ticks.
/// DETECTS: regeneration ignoring `natural_health_regeneration false`.
#[tokio::test(start_paused = true)]
async fn gamerule_natural_regeneration_false_suppresses_regen_at_full_food() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("NoRegen").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule natural_health_regeneration false",
        "commands.gamerule.set[natural_health_regeneration,false]",
        5,
    )
    .await;
    s.fixture_vitals(&a, 10.0, 20, 5.0, 0.0).await;
    s.tick(40).await;
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(10.0),
        "natural_health_regeneration=false must prevent saturation healing"
    );
    a.assert_healthy();
}

/// VANILLA: `MinecraftServer.onGameRuleChanged` (`MinecraftServer.java:2408`)
/// broadcasts `ClientboundGameEventPacket(IMMEDIATE_RESPAWN=11, 1.0F)` when
/// `immediate_respawn` is set to `true`, and `PlayerList.placeNewPlayer`
/// (`PlayerList.java:163, 167`) sets `Login.death_screen = !immediateRespawn`.
/// EXPECT: setting `gamerule immediate_respawn true` emits `GameEvent(11, 1.0)`
///   to online players and `Login { death_screen: false }` to a new joiner.
/// DETECTS: missing `GameEvent(11)` broadcast or stale `showDeathScreen` in `Login`.
#[tokio::test(start_paused = true)]
async fn gamerule_immediate_respawn_true_emits_game_event_and_hides_death_screen() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("First").await;
    s.grant_operator(&a).await;
    let mark = a.mark();
    s.command_feedback(
        &a,
        "gamerule immediate_respawn true",
        "commands.gamerule.set[immediate_respawn,true]",
        5,
    )
    .await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent { event: 11, param } if (param - 1.0).abs() < 1e-6
        )),
        "expected GameEvent(IMMEDIATE_RESPAWN=11, 1.0):\n{}",
        fmt_events(&ev)
    );

    let b = s.join("Second").await;
    let death_screen = b.st().events.iter().find_map(|e| match e.pkt {
        Cb::Login { death_screen, .. } => Some(death_screen),
        _ => None,
    });
    assert_eq!(
        death_screen,
        Some(false),
        "Login.death_screen must be false when immediate_respawn=true"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ServerPlayer.canHarmPlayer` (`ServerPlayer.java:1133`) ->
/// `ServerLevel.isPvpAllowed` (`ServerLevel.java:2018`) checks `GameRules.PVP`.
/// EXPECT: after `gamerule pvp false`, melee attacks between players deal 0
///   damage and emit `entity.player.attack.nodamage`.
/// DETECTS: `pvp` gamerule toggle ignored at runtime.
#[tokio::test(start_paused = true)]
async fn gamerule_pvp_false_blocks_player_melee_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Attacker").await;
    let b = s.join("Target").await;
    s.grant_operator(&a).await;
    let bid = b.entity();
    s.until(&a, 10, "target paired", |st| st.entities.contains_key(&bid))
        .await;

    s.command_feedback(
        &a,
        "gamerule pvp false",
        "commands.gamerule.set[pvp,false]",
        5,
    )
    .await;
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::attack(bid));
    s.tick(3).await;

    assert_eq!(
        b.st().health.map(|h| h.0),
        Some(20.0),
        "pvp=false must block PvP damage"
    );
    let nodamage = vanilla::sound("entity.player.attack.nodamage");
    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::Sound { sound, inline, .. }
                if *sound == nodamage || inline.as_deref() == Some("minecraft:entity.player.attack.nodamage")
        )),
        "expected entity.player.attack.nodamage when pvp=false:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    b.assert_healthy();
}
