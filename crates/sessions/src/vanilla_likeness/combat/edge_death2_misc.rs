//! Death side effects not covered by wave 1: spectator deaths, XP points
//! within a level, riding, fire and effects at death, open containers,
//! charged-creeper heads, and the oversized death message fallback.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerPlayer.java` `die`: CombatKill (with the
//!   `PacketSendListener.exceptionallySend` fallback), broadcast chat,
//!   `if (!isSpectator()) dropAllDeathLoot`, ..., `clearFire()`,
//!   `setTicksFrozen(0)`, `setSharedFlagOnFire(false)`, `recheckStatus`.
//!   It does NOT call `LivingEntity.die` (no `killedEntity` callback), does
//!   not remove effects, does not dismount and does not close menus.
//!   `restoreFrom(old, false)`: `KEEP_INVENTORY || old.isSpectator()` →
//!   `transferInventoryXpAndScore`.
//! - `world/entity/LivingEntity.java` `tickDeath`: `deathTime >= 20` →
//!   EntityEvent 60, `remove(KILLED)`; `remove` → `triggerOnDeathMobEffects`
//!   (`activeEffects.clear()`, no packet). `world/entity/Entity.java`
//!   `setRemoved`: `shouldDestroy` (KILLED) → `stopRiding()`.
//!   `world/entity/player/Player.java` `remove`: `hasContainerOpen()` →
//!   `doCloseContainer()` (ServerPlayer: `containerMenu.removed`, no
//!   ClientboundContainerClosePacket; only `closeContainer` sends one).
//!   `getBaseExperienceReward`: `!KEEP_INVENTORY && !isSpectator() ?
//!   min(experienceLevel * 7, 100) : 0` (levels only, never points).
//! - `world/entity/monster/Creeper.java` `killedEntity`: powered → the
//!   VICTIM's `dropFromLootTable(CHARGED_CREEPER)`; reached only from
//!   `LivingEntity.die`. `data/minecraft/loot_table/charged_creeper/
//!   root.json`: entries for piglin, creeper, skeleton, wither skeleton,
//!   zombie only; `charged_creeper/zombie.json`: one zombie_head.
//!   `data/minecraft/loot_table/entities/player.json`: no pools.
//! - `world/level/block/entity/ChestBlockEntity.java` `stopOpen` →
//!   `ContainerOpenersCounter.decrementOpeners` → `onClose` → `playSound(
//!   CHEST_CLOSE, BLOCKS, 0.5F, nextFloat() * 0.1F + 0.9F)` at the block
//!   centre.
//! - `network/PacketEncoder.java`: a skippable packet that fails to encode
//!   is skipped (`SkipPacketEncoderException`, no disconnect);
//!   `ClientboundPlayerCombatKillPacket` and `ClientboundSystemChatPacket`
//!   are skippable. `network/PacketSendListener.java` `exceptionallySend`
//!   sends the fallback packet on failure. Components are written as NBT
//!   (`ComponentSerialization.TRUSTED_STREAM_CODEC` →
//!   `FriendlyByteBuf.writeNbt` → `StringTag.write` → `DataOutput.writeUTF`,
//!   which throws for strings over 65535 encoded bytes).

use super::edge_death_common::*;
use super::edge_death2_support::*;
use super::edge_mobs_support::summon_configured;
use super::pvp_layers::{effect, hit};
use super::pvp_support::{begin_exact, end_exact, equip, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};

// ---- spectators -------------------------------------------------------------

/// VANILLA: `/kill` on a spectator: `genericKill` bypasses the spectator's
///   invulnerable abilities (`#bypasses_invulnerability`); `die` skips
///   `dropAllDeathLoot` for spectators (no items, no orbs; the reward would
///   be 0 anyway); the message is `death.attack.genericKill`. On respawn
///   `restoreFrom` copies the game mode (spectator, 3) and, because the old
///   player was a spectator, the inventory and experience.
/// EXPECT: CombatKill and chat `death.attack.genericKill[PvpDefender]`; no
///   item or orb entity; Respawn game type 3; SetExperience level 5; hotbar
///   slot 0 still 3 dirt.
/// DETECTS: spectators immune to /kill, spectator death drops, inventory
///   or XP wiped for spectators.
async fn spectator_kill(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    equip(b, &d, DEFENDER, &[(HOTBAR0, "dirt", 3)]).await;
    set_xp(b, &a, DEFENDER, 5, "levels").await;
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(&d, 3).await,
        Backend::Stock(s) => s.gamemode("spectator", DEFENDER).await,
    }
    b.tick_bulk(2).await;
    assert_eq!(d.st().game_mode, Some(3), "PRECONDITION spectator");
    let (am, dm) = (a.mark(), d.mark());
    admin(
        b,
        &a,
        "kill PvpDefender",
        "Killed PvpDefender",
        "commands.kill.success.single[",
    )
    .await;
    b.tick_bulk(3).await;
    let (a_ev, d_ev) = (a.events_since(am), d.events_since(dm));
    let want = "death.attack.genericKill[PvpDefender]".to_owned();
    assert_eq!(
        kill_messages(&d_ev)
            .into_iter()
            .map(|(_, p)| p)
            .collect::<Vec<_>>(),
        vec![want.clone()],
        "CombatKill:\n{}",
        quiet(&d_ev)
    );
    assert_eq!(death_chat(&a_ev), vec![want], "A's death chat");
    assert_eq!(
        item_drops(&a, &a_ev),
        Vec::<String>::new(),
        "spectator item drops"
    );
    assert_eq!(orb_values(&a_ev), Vec::<i32>::new(), "spectator orbs");
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    assert_eq!(v.respawn.1.game_type, 3, "spectator kept");
    let lvl = ev.iter().find_map(|e| match e.pkt {
        Cb::Experience { level, .. } => Some(level),
        _ => None,
    });
    assert_eq!(lvl, Some(5), "experience kept for a spectator");
    assert_eq!(
        slot_show(&d, HOTBAR0),
        "3xdirt",
        "inventory kept for a spectator"
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ---- experience points ------------------------------------------------------

/// D at `levels` levels plus `points` points dies to A's sword.
/// VANILLA: the reward is `min(level * 7, 100)` (points ignored), split by
///   `ExperienceOrb.getExperienceValue` into distinct values (no merging).
/// EXPECT: level 0 + 6 points → no orb; level 14 + 20 points → 98 = [73,
///   17, 7, 1].
/// DETECTS: rewards computed from total experience or progress points.
async fn xp_with_points(b: &Backend, levels: i32, points: i32, want: &[i32]) {
    let (a, d) = duelists(b, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    set_xp(b, &a, DEFENDER, levels, "levels").await;
    set_xp(b, &a, DEFENDER, points, "points").await;
    let xp = d.st().events.iter().rev().find_map(|e| match e.pkt {
        Cb::Experience {
            progress, level, ..
        } => Some((progress, level)),
        _ => None,
    });
    assert!(
        xp.is_some_and(|(p, l)| l == levels && p > 0.0),
        "PRECONDITION level {levels} with progress points: {xp:?}"
    );
    let am = a.mark();
    hit(b, &a, &d).await;
    assert_health(&d, 0.0, "PRECONDITION lethal sword hit");
    b.tick_bulk(3).await;
    let mut want = want.to_vec();
    want.sort_unstable();
    assert_eq!(
        orb_values(&a.events_since(am)),
        want,
        "orb values for level {levels} + {points} points"
    );
    a.assert_healthy();
}
async fn xp_level_0_points(b: &Backend) {
    xp_with_points(b, 0, 6, &[]).await;
}
async fn xp_level_14_points(b: &Backend) {
    xp_with_points(b, 14, 20, &[73, 17, 7, 1]).await;
}

// ---- riding -------------------------------------------------------------------

/// VANILLA: death does not dismount; the corpse is removed (`KILLED`,
///   `shouldDestroy`) on the 20th dead player tick and `setRemoved` calls
///   `stopRiding`; the minecart's `ServerEntity.sendChanges` then sends
///   SetPassengers(cart, []).
/// EXPECT: A sees SetPassengers(cart, [D]) before the kill; none with an
///   empty list in the first 10 player ticks after the lethal punch; exactly
///   one SetPassengers(cart, []) by 24 ticks.
/// DETECTS: dismount at death (vanilla keeps the corpse seated), never
///   dismounting.
/// LIMITS: stock uses the exact player-tick driver.
async fn riding_death(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let cart = summon_configured(b, &a, "minecart", [B_POS[0], B_POS[1], B_POS[2]], "{}").await;
    let m = a.mark();
    d.send(out::interact(cart, 0, [0.0, 0.5, 0.0], false));
    b.quiet().await;
    b.tick_bulk(3).await;
    let mounted = set_passengers(&a.events_since(m));
    assert!(
        mounted
            .iter()
            .any(|(v, p, _)| *v == cart && *p == vec![d.entity()]),
        "PRECONDITION D rides the minecart: {mounted:?}"
    );
    let am = a.mark();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 10).await;
    settle_exact(b).await;
    let early: Vec<_> = set_passengers(&a.events_since(am))
        .into_iter()
        .filter(|(v, p, _)| *v == cart && p.is_empty())
        .collect();
    ticks_exact(b, 14).await;
    settle_exact(b).await;
    end_exact(b).await;
    assert_health(&d, 0.0, "PRECONDITION lethal punch");
    assert_eq!(early, vec![], "no dismount in the first 10 dead ticks");
    let late: Vec<_> = set_passengers(&a.events_since(am))
        .into_iter()
        .filter(|(v, p, _)| *v == cart && p.is_empty())
        .collect();
    assert_eq!(
        late.len(),
        1,
        "one dismount by 24 ticks: {late:?}\n{}",
        quiet(&a.events_since(am))
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ---- fire and effects -----------------------------------------------------------

/// VANILLA: `die` calls `clearFire()` and `setSharedFlagOnFire(false)`; the
///   corpse's later `baseTick`s keep the flag clear (no fire ticks left).
/// EXPECT: A's view of D's shared flags has bit 0 (on fire) set after the
///   fire-aspect hit and clear 3 ticks after the lethal sourceless
///   `/damage`.
/// DETECTS: burning corpses (flag never cleared at death).
/// LIMITS: the killing blow is `/damage ... generic` (no entity), because
///   a fire-aspect killing blow re-ignites in `doPostAttackEffects` after
///   `die`.
async fn death_clears_fire(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    equip(
        b,
        &a,
        ATTACKER,
        &[(
            HOTBAR0,
            "diamond_sword[enchantments={\"minecraft:fire_aspect\":2}]",
            1,
        )],
    )
    .await;
    b.tick_bulk(CHARGE).await;
    weaken(b, &a, &d, DEFENDER, 12.0).await;
    hit(b, &a, &d).await;
    let id = d.entity();
    assert!(
        shared_flags(&a, id) & 1 != 0,
        "PRECONDITION D on fire after the fire-aspect hit: {}",
        shared_flags(&a, id)
    );
    damage(b, &a, DEFENDER, 1000.0, "generic", None).await;
    b.tick_bulk(3).await;
    assert_health(&d, 0.0, "PRECONDITION lethal /damage");
    assert_eq!(shared_flags(&a, id) & 1, 0, "on-fire flag after death");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: `die` keeps effects; at corpse removal (tick 20)
///   `triggerOnDeathMobEffects` clears them without packets; only the
///   respawn replaces the player. No RemoveMobEffect while dead.
/// EXPECT: no RemoveMobEffect for D within 25 player ticks of the lethal
///   punch; D's own effect view still holds Speed.
/// DETECTS: effects removed (with packets) at death or corpse removal.
/// LIMITS: stock uses the exact player-tick driver.
async fn effects_kept_while_dead(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    effect(b, &d, DEFENDER, "speed", 0).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let dm = d.mark();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 25).await;
    settle_exact(b).await;
    end_exact(b).await;
    assert_health(&d, 0.0, "PRECONDITION lethal punch");
    let id = d.entity();
    let removed: Vec<_> = d
        .events_since(dm)
        .iter()
        .filter(|e| matches!(e.pkt, Cb::RemoveMobEffect { id: t, .. } if t == id))
        .map(|e| format!("{:?}", e.pkt))
        .collect();
    assert_eq!(removed, Vec::<String>::new(), "RemoveMobEffect while dead");
    assert!(
        d.st().effects.contains_key(&vanilla::mob_effect("speed")),
        "D's effect view keeps Speed"
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ---- open containers ----------------------------------------------------------

const CHEST: [i32; 3] = [2, 64, 2];

/// VANILLA: death does not close the open chest menu (the chest stays
///   `stillValid`: same block entity, within range). Corpse removal on the
///   20th dead tick runs `Player.remove` → `doCloseContainer` (no
///   ContainerClose packet) → `ChestMenu.removed` → `stopOpen` → chest
///   close sound at the block centre (BLOCKS, volume 0.5, pitch in
///   [0.9, 1.0)).
/// EXPECT: D never receives ContainerClose (24 ticks); A hears no
///   `block.chest.close` in the first 18 dead ticks and exactly one by 24.
/// DETECTS: closing menus with a packet at death, never releasing the
///   chest (lid stuck open).
/// LIMITS: stock uses the exact player-tick driver; frozen stock runs no
///   block events, so the lid BlockEvent is not asserted.
async fn container_open_until_removal(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    // Placed by D itself (the SmolMC terrain fixture cannot create block
    // entities): the chest item on the top face of the grass below.
    equip(b, &d, DEFENDER, &[(HOTBAR0, "chest", 1)]).await;
    d.send(out::use_item_on(
        0,
        [CHEST[0], CHEST[1] - 1, CHEST[2]],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.until(&d, 8, "PRECONDITION chest placed", |st| {
        st.block(CHEST)
            .is_some_and(|s| vanilla::describe_state(s).starts_with("chest["))
    })
    .await;
    let m = d.mark();
    d.send(out::use_item_on(0, CHEST, 1, [0.5, 1.0, 0.5], false, 2));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert!(
        d.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::OpenScreen { .. })),
        "PRECONDITION chest opened:\n{}",
        quiet(&d.events_since(m))
    );
    let (am, dm) = (a.mark(), d.mark());
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 18).await;
    settle_exact(b).await;
    let early = sounds(&a.events_since(am))
        .into_iter()
        .filter(|s| s.name == "block.chest.close")
        .count();
    ticks_exact(b, 6).await;
    settle_exact(b).await;
    end_exact(b).await;
    assert_health(&d, 0.0, "PRECONDITION lethal punch");
    let closes: Vec<_> = d
        .events_since(dm)
        .iter()
        .filter(|e| matches!(e.pkt, Cb::ContainerClose { .. }))
        .map(|e| format!("{:?}", e.pkt))
        .collect();
    assert_eq!(
        closes,
        Vec::<String>::new(),
        "ContainerClose to the dead player"
    );
    assert_eq!(early, 0, "chest close sound before corpse removal");
    let late: Vec<Snd> = sounds(&a.events_since(am))
        .into_iter()
        .filter(|s| s.name == "block.chest.close")
        .collect();
    assert_eq!(late.len(), 1, "one chest close sound by 24 ticks: {late:?}");
    let s = &late[0];
    assert_eq!(
        (s.pos, s.source, s.volume),
        (sound_pos([2.5, 64.5, 2.5]), 4, 0.5),
        "chest close sound {s:?}"
    );
    assert!((0.9..1.0).contains(&s.pitch), "pitch {}", s.pitch);
    a.assert_healthy();
    d.assert_healthy();
}

// ---- charged creepers -----------------------------------------------------------

const CREEPER: &str = "{powered:1b,Fuse:5,ignited:1b,NoAI:1b}";

/// A moved out of blast range (20 blocks), `mob_griefing` false (no block
/// drops), then a charged, ignited creeper (fuse 5) at `creeper`.
async fn charged_blast(
    b: &Backend,
    a: &Client,
    creeper: [f64; 3],
    extra: Option<([f64; 3], &str, &str)>,
) {
    relocate(b, a, ATTACKER, [0.5, 64.0, 20.5], YAW_POS_Z).await;
    gamerule(b, a, "mob_griefing", "false").await;
    if let Some((pos, kind, nbt)) = extra {
        summon_configured(b, a, kind, pos, nbt).await;
    }
    summon_configured(b, a, "creeper", creeper, CREEPER).await;
    b.tick_bulk(10).await;
}

/// VANILLA: a player killed by a charged creeper: `ServerPlayer.die` never
///   calls `Creeper.killedEntity`, the player has no loot table, and the
///   charged-creeper table has no player entry → no player head. D's
///   inventory is empty → no item entity at all.
/// EXPECT: D's CombatKill `death.attack.explosion.player[PvpDefender,
///   entity.minecraft.creeper]` (precondition: the creeper killed D); A sees
///   no item entity (in particular no player_head).
/// DETECTS: player heads from charged creepers.
async fn charged_creeper_player(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    charged_blast(b, &a, [4.5, 64.0, 0.5], None).await;
    let kill: Vec<String> = kill_messages(&d.events_since(dm))
        .into_iter()
        .map(|(_, p)| p)
        .collect();
    assert_eq!(
        kill,
        vec!["death.attack.explosion.player[PvpDefender,entity.minecraft.creeper]".to_owned()],
        "PRECONDITION the charged creeper killed D:\n{}",
        quiet(&d.events_since(dm))
    );
    assert_eq!(
        item_drops(&a, &a.events_since(am)),
        Vec::<String>::new(),
        "item entities after the player's death"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA (control for the setup above): a zombie killed by the same
///   blast → `LivingEntity.die` → `Creeper.killedEntity` → the zombie's
///   `charged_creeper/zombie` entry: one zombie_head.
/// EXPECT: exactly one `1xzombie_head` item entity (other zombie loot is
///   random and not counted).
/// DETECTS: a setup in which charged creepers drop nothing (which would
///   make the player test vacuous).
async fn charged_creeper_zombie_control(b: &Backend) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let am = a.mark();
    charged_blast(
        b,
        &a,
        [14.5, 64.0, 12.5],
        Some((
            [12.5, 64.0, 12.5],
            "zombie",
            "{NoAI:1b,PersistenceRequired:1b,Silent:1b}",
        )),
    )
    .await;
    let heads = item_drops(&a, &a.events_since(am))
        .into_iter()
        .filter(|s| s.ends_with("xzombie_head"))
        .collect::<Vec<_>>();
    assert_eq!(heads, vec!["1xzombie_head".to_owned()], "zombie heads");
    a.assert_healthy();
}

// ---- oversized death message ------------------------------------------------------

/// VANILLA: a marker (never tracked: `clientTrackingRange(0)`) named with
///   70000 `x` causes the death (`/damage ... mob_attack by` it, not
///   living → no difficulty scaling). The message `death.attack.mob[victim,
///   name]` holds a 70000-byte string; `StringTag.write` → `writeUTF`
///   throws, the skippable CombatKill is skipped and `exceptionallySend`
///   (`ServerPlayer.die`, ServerPlayer.java:1001,
///   `PacketSendListener.exceptionallySend`) sends
///   `death.attack.even_more_magic[victim]` (en_us.json:3438) with hover
///   `death.attack.message_too_long[<yellow literal>]` (en_us.json:3477),
///   the literal being `deathMessage.getString(256)` with the server's
///   en_us template "%1$s was slain by %2$s": "PvpDefender was slain by "
///   + 231 `x`. The broadcast SystemChat fails the same way and is skipped
///   (no disconnect).
/// EXPECT: D's CombatKill is exactly that fallback; A receives no death
///   chat; both stay connected.
/// DETECTS: disconnects on oversized death messages, missing fallback,
///   wrong truncation length.
/// LIMITS (production blockers, all reported; the assertion below stays
///   full end-to-end): the 70000-byte name makes the summon command a
///   ~70 KB packet. Vanilla accepts it (frame cap 2^21-1: netty
///   `Varint21FrameDecoder` via `Connection.java:517`) and the console has
///   no length cap. SmolMC rejects BOTH setup paths: the transport inbound
///   frame cap is 64 KiB (`CONTROL_LIMIT`, transport.rs:21 — the frame is
///   rejected post-compression AND post-decompression, disconnecting the
///   client), and `Service::run_console` caps commands at 32,500 chars
///   (lib.rs:1793). The console arm below matches stock's admin setup
///   (`op_command` runs the console on stock) and fails with a precise
///   MISSING FUNCTIONALITY panic; the old client-command arm failed
///   opaquely (frame rejection → EOF → condition timeout). Even with the
///   name set, SmolMC additionally cannot trigger the scenario: `/damage
///   ... by <marker>` needs a non-`MobKind` damage source
///   (`selector_mob`, combat.rs:29) and the encode-fail death-message
///   fallback is unimplemented (no `even_more_magic`/`message_too_long`
///   anywhere in production). The marker's existence is not
///   independently observable (markers are never sent); the `/damage`
///   step is its effect proof on stock.
async fn message_too_long(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let name = "x".repeat(70_000);
    let cmd = format!("summon minecraft:marker 8 64 8 {{CustomName:\"{name}\"}}");
    match b {
        Backend::Stock(s) => {
            s.run(&cmd, "Summoned new").await;
        }
        Backend::SmolMc(s) => s.console(&cmd).await,
    }
    b.tick_bulk(2).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(
        b,
        &a,
        DEFENDER,
        1000.0,
        "mob_attack",
        Some("@e[type=minecraft:marker,limit=1]"),
    )
    .await;
    b.tick_bulk(3).await;
    let dev = d.events_since(dm);
    assert_health(&d, 0.0, "PRECONDITION lethal /damage");
    let msgs: Vec<Text> = dev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerCombatKill { message, .. } => Some(message.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        msgs.iter().map(Text::plain).collect::<Vec<_>>(),
        vec!["death.attack.even_more_magic[PvpDefender]".to_owned()],
        "fallback CombatKill:\n{}",
        quiet(&dev)
    );
    let hover = msgs[0]
        .0
        .get("hover_event")
        .expect("hover_event on the fallback");
    assert_eq!(hover.get("action").and_then(Nbt::as_str), Some("show_text"));
    let value = hover.get("value").expect("hover text");
    let truncated = format!(
        "PvpDefender was slain by {}",
        "x".repeat(256 - "PvpDefender was slain by ".len())
    );
    assert_eq!(truncated.len(), 256);
    assert_eq!(
        Text(value.clone()).plain(),
        format!("death.attack.message_too_long[{truncated}]"),
        "hover explanation"
    );
    let arg = value
        .get("with")
        .and_then(|w| nth(w, 0))
        .expect("truncated argument");
    assert_eq!(
        arg.get("color").and_then(Nbt::as_str),
        Some("yellow"),
        "truncated text colour"
    );
    assert_eq!(
        death_chat(&a.events_since(am)),
        Vec::<String>::new(),
        "the oversized SystemChat is skipped"
    );
    a.assert_healthy();
    d.assert_healthy();
}

super::edge_mobs_support::dual! {
    spectator_kill_no_drops_keeps_inventory_xp / stock_spectator_kill_no_drops_keeps_inventory_xp => spectator_kill();
    xp_level_0_with_points_no_orbs / stock_xp_level_0_with_points_no_orbs => xp_level_0_points();
    xp_level_14_with_points_still_98 / stock_xp_level_14_with_points_still_98 => xp_level_14_points();
    death_keeps_rider_until_corpse_removal / stock_death_keeps_rider_until_corpse_removal => riding_death();
    death_clears_fire_flag / stock_death_clears_fire_flag => death_clears_fire();
    effects_not_removed_while_dead / stock_effects_not_removed_while_dead => effects_kept_while_dead();
    open_chest_closed_silently_at_corpse_removal / stock_open_chest_closed_silently_at_corpse_removal => container_open_until_removal();
    charged_creeper_kill_drops_no_player_head / stock_charged_creeper_kill_drops_no_player_head => charged_creeper_player();
    charged_creeper_zombie_head_control / stock_charged_creeper_zombie_head_control => charged_creeper_zombie_control();
    oversized_death_message_even_more_magic / stock_oversized_death_message_even_more_magic => message_too_long();
}
