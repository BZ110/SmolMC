//! Join sequence parity.
//!
//! VANILLA SOURCE
//! - `server/players/PlayerList.java` `placeNewPlayer` (lines ~150-205):
//!   sends, in order, Login; ChangeDifficulty; PlayerAbilities; SetHeldSlot;
//!   UpdateRecipes; EntityEvent (permission level, `sendPlayerPermissionLevel`);
//!   RecipeBookSettings + RecipeBookAdd (`ServerRecipeBook.sendInitialRecipeBook`);
//!   scoreboard state; broadcast SystemChat `multiplayer.player.joined`;
//!   PlayerPosition (`ServerGamePacketListenerImpl.teleport`); ServerData;
//!   PlayerInfoUpdate (all players, then broadcast of the joiner);
//!   `sendLevelInfo` = InitializeBorder, SetTime (clock full sync),
//!   SetDefaultSpawnPosition, [weather], GameEvent LEVEL_CHUNKS_LOAD_START,
//!   TickingState, TickingStep; then active effects, PostEffects and
//!   `initInventoryMenu` (ContainerSetContent window 0).
//! - Login packet fields: `ClientboundLoginPacket.STREAM_CODEC`, values from
//!   `placeNewPlayer` + `ServerPlayer.createCommonSpawnInfo`; game rule
//!   defaults in `world/level/gamerules/GameRules.java` (immediate_respawn,
//!   reduced_debug_info, limited_crafting all `false`).
//!
//! PRECONDITIONS: fresh survival server (harness `Spec::survival`), one
//! player, first join. A default vanilla dedicated server has three levels
//! (overworld, the_nether, the_end) and difficulty EASY
//! (`DedicatedServerProperties.difficulty` default).
//!
//! LIMITS: SmolMC is configured by the harness, not by server.properties,
//! so values that are pure vanilla *configuration* (max players, view
//! distance, MOTD) are not asserted. Values that vanilla derives from game
//! rules or hard-coded behaviour are asserted.
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// Joins one player and returns the packets received up to and including
/// the first ContainerSetContent for window 0 (the end of
/// `placeNewPlayer`), or the first 400 packets if that never arrives.
async fn join_sequence() -> (Server, Client, Vec<Event>) {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("Alice").await;
    server.tick(2).await;
    let ev = a.st().events.clone();
    let end = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::ContainerContent { window: 0, .. }))
        .map_or(ev.len().min(400), |i| i + 1);
    (server, a, ev[..end].to_vec())
}
fn ids(ev: &[Event]) -> Vec<i32> {
    ev.iter().map(|e| e.id).collect()
}
fn login(ev: &[Event]) -> Cb {
    ev.iter()
        .find(|e| e.id == cb::LOGIN)
        .map(|e| e.pkt.clone())
        .unwrap_or_else(|| panic!("no Login packet in join sequence:\n{}", fmt_events(ev)))
}

/// VANILLA: Login is the first Play packet (`placeNewPlayer` sends it before
/// anything else; configuration ends with FinishConfiguration).
/// DETECTS: packets sent before Login (the vanilla client has no level yet
/// and drops/crashes on world packets).
#[tokio::test(start_paused = true)]
async fn join_first_play_packet_is_login() {
    let (_s, a, ev) = join_sequence().await;
    assert_eq!(
        ev.first().map(|e| e.id),
        Some(cb::LOGIN),
        "first Play packet must be Login; got:\n{}",
        fmt_events(&ev[..ev.len().min(5)])
    );
    a.assert_healthy();
}

/// VANILLA: `ClientboundLoginPacket(..., levelData.isHardcore(), ...)`; a
/// default world is not hardcore. Field `hardcore` must be false.
#[tokio::test(start_paused = true)]
async fn join_login_is_not_hardcore() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login { hardcore, .. } = login(&ev) else {
        unreachable!()
    };
    assert!(!hardcore);
}

/// VANILLA: `this.server.levelKeys()` lists every loaded level; a vanilla
/// dedicated server always loads minecraft:overworld, minecraft:the_nether
/// and minecraft:the_end (`MinecraftServer.createLevels`).
/// DETECTS: custom/non-vanilla dimension keys, missing vanilla levels.
#[tokio::test(start_paused = true)]
async fn join_login_lists_the_three_vanilla_dimensions() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login { mut dimensions, .. } = login(&ev) else {
        unreachable!()
    };
    dimensions.sort();
    assert_eq!(
        dimensions,
        [
            "minecraft:overworld",
            "minecraft:the_end",
            "minecraft:the_nether"
        ]
    );
}

/// VANILLA: new players spawn in the overworld (`PlayerList.placeNewPlayer`
/// → `server.findRespawnDimension()` → `Level.OVERWORLD` by default);
/// `CommonPlayerSpawnInfo.dimension` is `minecraft:overworld`.
#[tokio::test(start_paused = true)]
async fn join_login_dimension_is_overworld() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login { dimension, .. } = login(&ev) else {
        unreachable!()
    };
    assert_eq!(dimension, "minecraft:overworld");
}

/// VANILLA: `CommonPlayerSpawnInfo.dimensionType` is the holder of the
/// overworld dimension type, encoded as its index in the dimension_type
/// registry the server synchronised during configuration.
/// DETECTS: dimension type index that does not refer to
/// minecraft:overworld in the registry the client actually received.
#[tokio::test(start_paused = true)]
async fn join_login_dimension_type_refers_to_synced_overworld() {
    let (_s, a, ev) = join_sequence().await;
    let Cb::Login { dim_type, .. } = login(&ev) else {
        unreachable!()
    };
    let expected = a
        .st()
        .registry_index("minecraft:dimension_type", "minecraft:overworld");
    assert_eq!(
        Some(dim_type),
        expected,
        "dimension_type registry received: {:?}",
        a.st().registries.get("minecraft:dimension_type")
    );
}

/// VANILLA: a first-time player has no previous game mode:
/// `ServerPlayerGameMode.previousGameModeForPlayer` is null →
/// `GameType.OPTIONAL_STREAM_CODEC` writes 0 (decoded here as -1). Survival
/// server default game mode is SURVIVAL (id 0).
#[tokio::test(start_paused = true)]
async fn join_login_game_mode_survival_without_previous_mode() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login {
        game_mode,
        prev_game_mode,
        ..
    } = login(&ev)
    else {
        unreachable!()
    };
    assert_eq!((game_mode, prev_game_mode), (0, -1));
}

/// VANILLA: `GameRules.REDUCED_DEBUG_INFO` default false;
/// `showDeathScreen = !IMMEDIATE_RESPAWN` = true; `LIMITED_CRAFTING` false.
#[tokio::test(start_paused = true)]
async fn join_login_game_rule_flags_match_vanilla_defaults() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login {
        reduced_debug,
        death_screen,
        limited_crafting,
        ..
    } = login(&ev)
    else {
        unreachable!()
    };
    assert_eq!(
        (reduced_debug, death_screen, limited_crafting),
        (false, true, false)
    );
}

/// VANILLA: `createCommonSpawnInfo`: isDebug = `level.isDebug()` (false),
/// lastDeathLocation empty on first join, portalCooldown =
/// `getPortalCooldown()` = 0 for a new entity.
#[tokio::test(start_paused = true)]
async fn join_login_debug_death_location_and_portal_cooldown() {
    let (_s, _a, ev) = join_sequence().await;
    let Cb::Login {
        debug,
        death_loc,
        portal_cooldown,
        ..
    } = login(&ev)
    else {
        unreachable!()
    };
    assert_eq!((debug, death_loc, portal_cooldown), (false, false, 0));
}

/// VANILLA: the Login entity ID is the player's entity ID, used by every
/// later self-referencing packet (`ClientboundSetEntityDataPacket`,
/// `ClientboundUpdateAttributesPacket`, ...). The attributes sent for the
/// player must carry that same ID.
#[tokio::test(start_paused = true)]
async fn join_self_packets_use_login_entity_id() {
    let (_s, a, ev) = join_sequence().await;
    let me = a.entity();
    let mut self_packets = 0usize;
    for e in &ev {
        match &e.pkt {
            Cb::UpdateAttributes { id, .. }
            | Cb::EntityData { id, .. }
            | Cb::EntityEvent { id, .. } => {
                assert_eq!(*id, me, "self packet {:?} for wrong entity", e.pkt);
                self_packets += 1;
            }
            _ => {}
        }
    }
    assert!(
        self_packets > 0,
        "join sequence must include at least one entity-addressed self packet (EntityEvent/UpdateAttributes/EntityData):\n{}",
        fmt_events(&ev)
    );
}

/// VANILLA: `placeNewPlayer` sends ClientboundChangeDifficultyPacket
/// immediately after Login. Dedicated server default difficulty is EASY
/// (id 1, `Difficulty.EASY`), not locked.
/// DETECTS: missing difficulty packet (client then shows its own default),
/// wrong difficulty, wrong position in the sequence.
#[tokio::test(start_paused = true)]
async fn join_second_packet_is_change_difficulty_easy_unlocked() {
    let (_s, _a, ev) = join_sequence().await;
    let second = ev
        .get(1)
        .unwrap_or_else(|| panic!("join sequence too short:\n{}", fmt_events(&ev)));
    assert_eq!(
        second.id,
        cb::CHANGE_DIFFICULTY,
        "second packet; sequence:\n{}",
        fmt_events(&ev[..ev.len().min(8)])
    );
    assert_eq!(
        second.raw,
        vec![1, 0],
        "Difficulty VarInt EASY=1, locked=false"
    );
}

/// VANILLA: `new ClientboundPlayerAbilitiesPacket(player.getAbilities())` for
/// survival: invulnerable/flying/mayfly/instabuild false (flags 0), fly
/// speed 0.05, walk speed 0.1 (`Abilities` defaults).
#[tokio::test(start_paused = true)]
async fn join_abilities_are_survival_defaults() {
    let (_s, _a, ev) = join_sequence().await;
    let ab: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerAbilities {
                flags,
                fly_speed,
                walk_speed,
            } => Some((flags, fly_speed, walk_speed)),
            _ => None,
        })
        .collect();
    assert_eq!(ab.first().copied(), Some((0, 0.05, 0.1)));
}

/// VANILLA: `ClientboundSetHeldSlotPacket(inventory.getSelectedSlot())` is
/// sent during join; a new player's selected slot is 0.
#[tokio::test(start_paused = true)]
async fn join_sends_held_slot_zero() {
    let (_s, _a, ev) = join_sequence().await;
    let held: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::HeldSlot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        [0],
        "exactly one SetHeldSlot(0) during placeNewPlayer"
    );
}

/// VANILLA: `sendPlayerPermissionLevel` sends ClientboundEntityEventPacket
/// (player, 24 + level); a non-operator gets event 24 (`ALL`).
/// DETECTS: missing permission event (client keeps stale op UI), wrong level.
#[tokio::test(start_paused = true)]
async fn join_sends_permission_level_entity_event() {
    let (_s, a, ev) = join_sequence().await;
    let me = a.entity();
    let perm: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event } if id == me && (24..=28).contains(&event) => Some(event),
            _ => None,
        })
        .collect();
    assert_eq!(
        perm,
        [24],
        "one permission-level event 24 for a non-op player"
    );
}

/// VANILLA: `ServerRecipeBook.sendInitialRecipeBook` sends
/// ClientboundRecipeBookSettingsPacket then ClientboundRecipeBookAddPacket.
#[tokio::test(start_paused = true)]
async fn join_sends_recipe_book_settings_before_recipe_book_add() {
    let (_s, _a, ev) = join_sequence().await;
    let v = ids(&ev);
    let settings = v.iter().position(|&i| i == cb::RECIPE_BOOK_SETTINGS);
    let add = v.iter().position(|&i| i == cb::RECIPE_BOOK_ADD);
    assert!(settings.is_some(), "no RecipeBookSettings during join");
    assert!(add.is_some(), "no RecipeBookAdd during join");
    assert!(
        settings < add,
        "RecipeBookSettings must precede RecipeBookAdd"
    );
}

/// VANILLA: the join announcement is a broadcast system message
/// `multiplayer.player.joined` with the player's display name, YELLOW,
/// overlay=false; the joining player receives it too (broadcastSystemMessage
/// iterates all players, the joiner is in the list only after... ). NOTE:
/// `this.players.add(player)` happens *after* the broadcast, so the joiner
/// does NOT receive its own join message in vanilla.
/// DETECTS: self-delivery of the joined message, non-vanilla text.
#[tokio::test(start_paused = true)]
async fn join_joiner_does_not_receive_own_join_message() {
    let (_s, _a, ev) = join_sequence().await;
    let own: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, .. }
                if text.translate_key() == Some("multiplayer.player.joined") =>
            {
                Some(text.plain())
            }
            _ => None,
        })
        .collect();
    assert!(
        own.is_empty(),
        "vanilla broadcasts the join message before adding the joiner to the player list: {own:?}"
    );
}

/// VANILLA: an existing player receives `multiplayer.player.joined` with the
/// new player's display name as argument (`Component.translatable(...,
/// player.getDisplayName())`), overlay false.
#[tokio::test(start_paused = true)]
async fn join_existing_player_receives_translatable_join_message() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("Alice").await;
    let m = a.mark();
    let _b = server.join("Bob").await;
    server.tick(2).await;
    let ev = a.events_since(m);
    let msgs: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay } => Some((
                text.translate_key().map(str::to_owned),
                text.plain(),
                *overlay,
            )),
            _ => None,
        })
        .collect();
    let joined: Vec<_> = msgs
        .iter()
        .filter(|m| m.0.as_deref() == Some("multiplayer.player.joined"))
        .collect();
    assert_eq!(
        joined.len(),
        1,
        "Alice must see exactly one join message for Bob; system messages: {msgs:?}"
    );
    assert!(
        joined[0].1.contains("Bob"),
        "join message argument must be Bob's display name: {:?}",
        joined[0]
    );
    assert!(!joined[0].2, "join message is chat, not overlay");
}

/// VANILLA: the first teleport id is 1 (`++awaitingTeleport` from 0), with
/// no relative flags and zero delta movement (`teleport(x,y,z,yRot,xRot)`
/// uses `Relative` empty set and `Vec3.ZERO`).
#[tokio::test(start_paused = true)]
async fn join_first_teleport_id_one_absolute_zero_velocity() {
    let (_s, _a, ev) = join_sequence().await;
    let tp: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                teleport,
                vel,
                relatives,
                ..
            } => Some((teleport, vel, relatives)),
            _ => None,
        })
        .collect();
    assert_eq!(tp.first().copied(), Some((1, [0.0; 3], 0)));
}

/// VANILLA: the joiner receives a PlayerInfoUpdate created by
/// `createPlayerInitializing`, whose action set is ADD_PLAYER,
/// INITIALIZE_CHAT, UPDATE_GAME_MODE, UPDATE_LISTED, UPDATE_LATENCY,
/// UPDATE_DISPLAY_NAME, UPDATE_HAT, UPDATE_LIST_ORDER. These are all eight
/// `Action` constants (ADD_PLAYER 0, INITIALIZE_CHAT 1, UPDATE_GAME_MODE 2,
/// UPDATE_LISTED 3, UPDATE_LATENCY 4, UPDATE_DISPLAY_NAME 5,
/// UPDATE_LIST_ORDER 6, UPDATE_HAT 7); `writeEnumSet` writes a FixedBitSet
/// of 8 bits indexed by ordinal → one byte 0xFF.
/// DETECTS: tab-list entries missing chat session, latency, hat or order
/// fields that a vanilla client expects to be initialised.
#[tokio::test(start_paused = true)]
async fn join_player_info_initializing_action_set_is_complete() {
    let (_s, _a, ev) = join_sequence().await;
    let infos: Vec<_> = ev
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
        .collect();
    assert!(!infos.is_empty(), "no PlayerInfoUpdate during join");
    // FriendlyByteBuf.writeEnumSet: FixedBitSet of Action.values().length (8) bits = 1 byte.
    assert_eq!(
        infos[0].raw.first().copied(),
        Some(0xff),
        "action set of first PlayerInfoUpdate"
    );
}

/// VANILLA: `sendLevelInfo` sends ClientboundInitializeBorderPacket. The
/// border comes from `ServerLevel.getWorldBorder()`, which creates the
/// saved data with `WorldBorder.Settings.DEFAULT` and calls
/// `applyInitialSettings`: center (0,0), size 5.9999968E7 (old == lerp
/// target for a static extent), lerp 0, warning blocks 5, warning time
/// **300** (Settings.DEFAULT; the constructor's 15 is overwritten), and
/// absolute max 29999984 (constructor; not part of Settings).
#[tokio::test(start_paused = true)]
async fn join_sends_default_world_border() {
    let (_s, _a, ev) = join_sequence().await;
    let b = ev
        .iter()
        .find(|e| e.id == cb::INITIALIZE_BORDER)
        .unwrap_or_else(|| panic!("no InitializeBorder during join:\n{}", fmt_events(&ev)));
    let mut r = crate::vanilla_likeness::harness::codec::Rd::new(&b.raw);
    let v = (
        r.f64().unwrap(),
        r.f64().unwrap(),
        r.f64().unwrap(),
        r.f64().unwrap(),
        r.varlong().unwrap(),
        r.varint().unwrap(),
        r.varint().unwrap(),
        r.varint().unwrap(),
    );
    assert_eq!(
        v,
        (0.0, 0.0, 5.9999968E7, 5.9999968E7, 0, 29_999_984, 5, 300)
    );
}

/// VANILLA: `sendLevelInfo` order: InitializeBorder, SetTime (full clock
/// sync), SetDefaultSpawnPosition, GameEvent(13 LEVEL_CHUNKS_LOAD_START),
/// TickingState, TickingStep (weather packets only when raining).
#[tokio::test(start_paused = true)]
async fn join_level_info_packets_in_vanilla_order() {
    let (_s, _a, ev) = join_sequence().await;
    let wanted = [
        cb::INITIALIZE_BORDER,
        cb::SET_TIME,
        cb::SET_DEFAULT_SPAWN_POSITION,
        cb::GAME_EVENT,
        cb::TICKING_STATE,
        cb::TICKING_STEP,
    ];
    let start = ev
        .iter()
        .position(|e| e.id == cb::INITIALIZE_BORDER)
        .unwrap_or_else(|| panic!("no InitializeBorder:\n{}", fmt_events(&ev)));
    let got: Vec<i32> = ev[start..]
        .iter()
        .map(|e| e.id)
        .filter(|i| wanted.contains(i))
        .take(6)
        .collect();
    assert_eq!(got, wanted, "sendLevelInfo order");
}

/// VANILLA: GameEvent LEVEL_CHUNKS_LOAD_START (id 13, param 0) is sent
/// exactly once per join (`sendLevelInfo`).
#[tokio::test(start_paused = true)]
async fn join_level_chunks_load_start_sent_once() {
    let (_s, _a, ev) = join_sequence().await;
    let n = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::GameEvent { event: 13, param } if param == 0.0))
        .count();
    assert_eq!(n, 1);
}

/// VANILLA: `ServerTickRateManager.updateJoiningPlayer` sends TickingState
/// (rate 20.0, frozen false) and TickingStep (0) to the joiner.
#[tokio::test(start_paused = true)]
async fn join_sends_ticking_state_twenty_unfrozen_and_step_zero() {
    let (_s, _a, ev) = join_sequence().await;
    let st = ev
        .iter()
        .find(|e| e.id == cb::TICKING_STATE)
        .map(|e| e.raw.clone());
    let step = ev
        .iter()
        .find(|e| e.id == cb::TICKING_STEP)
        .map(|e| e.raw.clone());
    let mut want = 20.0f32.to_be_bytes().to_vec();
    want.push(0);
    assert_eq!(st, Some(want), "TickingState(20.0, false)");
    assert_eq!(step, Some(vec![0]), "TickingStep(0)");
}

/// VANILLA: `player.sendPostEffects()` always sends ClientboundPostEffects
/// during join (empty list for a new player).
#[tokio::test(start_paused = true)]
async fn join_sends_post_effects() {
    let (_s, _a, ev) = join_sequence().await;
    let pe = ev
        .iter()
        .find(|e| e.id == cb::POST_EFFECTS)
        .map(|e| e.raw.clone());
    assert_eq!(
        pe,
        Some(vec![0]),
        "PostEffects with an empty identifier list"
    );
}

/// VANILLA: `ServerPlayer.sendServerStatus` → ClientboundServerDataPacket
/// during join when the server has a status (dedicated servers always do).
#[tokio::test(start_paused = true)]
async fn join_sends_server_data() {
    let (_s, _a, ev) = join_sequence().await;
    assert!(
        ev.iter().any(|e| e.id == cb::SERVER_DATA),
        "no ServerData during join"
    );
}

/// VANILLA: `initInventoryMenu` sends ContainerSetContent for window 0 with
/// exactly 46 slots (InventoryMenu: 5 crafting, 4 armour, 27 main, 9 hotbar,
/// 1 offhand) and stateId 1. stateId: `sendAllDataToRemote` →
/// `ServerPlayer.containerSynchronizer.sendInitialData` sends
/// `container.incrementStateId()`; a fresh menu's stateId is 0, so the
/// first full sync carries 1 (`(0 + 1) & 32767`).
#[tokio::test(start_paused = true)]
async fn join_inventory_sync_has_46_slots_and_state_id_one() {
    let (_s, _a, ev) = join_sequence().await;
    let c = ev.iter().find_map(|e| match &e.pkt {
        Cb::ContainerContent {
            window: 0,
            state,
            items,
            ..
        } => Some((*state, items.len())),
        _ => None,
    });
    assert_eq!(c, Some((1, 46)));
}

/// VANILLA: a new survival player starts with an empty inventory and an
/// empty cursor (`Inventory` constructed empty; no starter kit exists in
/// vanilla).
/// DETECTS: server-side starter kits (a product policy divergence).
#[tokio::test(start_paused = true)]
async fn join_new_player_inventory_is_empty() {
    let (_s, _a, ev) = join_sequence().await;
    let Some(Cb::ContainerContent { items, carried, .. }) = ev
        .iter()
        .map(|e| e.pkt.clone())
        .find(|p| matches!(p, Cb::ContainerContent { window: 0, .. }))
    else {
        panic!("no inventory sync");
    };
    let non_empty: Vec<_> = items
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| format!("{i}:{}", s.show()))
        .collect();
    assert!(
        non_empty.is_empty() && carried.is_empty(),
        "vanilla new player has no items: {non_empty:?}, cursor {}",
        carried.show()
    );
}

/// VANILLA: relative order of the placeNewPlayer packets that precede the
/// level info: Login < ChangeDifficulty < PlayerAbilities < SetHeldSlot <
/// UpdateRecipes < RecipeBookSettings < PlayerPosition < PlayerInfoUpdate <
/// InitializeBorder < ContainerSetContent.
#[tokio::test(start_paused = true)]
async fn join_core_packet_relative_order() {
    let (_s, _a, ev) = join_sequence().await;
    let wanted = [
        cb::LOGIN,
        cb::CHANGE_DIFFICULTY,
        cb::PLAYER_ABILITIES,
        cb::SET_HELD_SLOT,
        cb::UPDATE_RECIPES,
        cb::RECIPE_BOOK_SETTINGS,
        cb::PLAYER_POSITION,
        cb::PLAYER_INFO_UPDATE,
        cb::INITIALIZE_BORDER,
        cb::CONTAINER_SET_CONTENT,
    ];
    let firsts: Vec<Option<usize>> = wanted
        .iter()
        .map(|w| ev.iter().position(|e| e.id == *w))
        .collect();
    let missing: Vec<String> = wanted
        .iter()
        .zip(&firsts)
        .filter(|(_, f)| f.is_none())
        .map(|(w, _)| format!("{w:#04x}"))
        .collect();
    assert!(
        missing.is_empty(),
        "packets missing from join: {missing:?}\n{}",
        fmt_events(&ev)
    );
    let order: Vec<usize> = firsts.into_iter().flatten().collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(
        order,
        sorted,
        "first-occurrence order differs from placeNewPlayer:\n{}",
        fmt_events(&ev)
    );
}

/// VANILLA: the overworld spawn position packet (`level.getRespawnData()`,
/// `LevelData.RespawnData.STREAM_CODEC` = GlobalPos(dimension, pos), yaw,
/// pitch) names minecraft:overworld.
#[tokio::test(start_paused = true)]
async fn join_default_spawn_position_is_in_overworld() {
    let (_s, _a, ev) = join_sequence().await;
    let raw = ev
        .iter()
        .find(|e| e.id == cb::SET_DEFAULT_SPAWN_POSITION)
        .map(|e| e.raw.clone())
        .expect("SetDefaultSpawnPosition");
    let mut r = crate::vanilla_likeness::harness::codec::Rd::new(&raw);
    assert_eq!(r.identifier().unwrap(), "minecraft:overworld");
}

/// VANILLA: the client must never receive a packet type that does not
/// exist in protocol 777 (IDs outside packets.json play/clientbound).
#[tokio::test(start_paused = true)]
async fn join_stream_uses_only_valid_clientbound_ids() {
    let (s, a, _) = join_sequence().await;
    s.tick(40).await;
    let max = vanilla::play_cb::SHOW_DIALOG.max(vanilla::play_cb::CLEAR_DIALOG);
    let bad: Vec<i32> = a
        .st()
        .events
        .iter()
        .map(|e| e.id)
        .filter(|i| !(0..=max).contains(i))
        .collect();
    assert!(bad.is_empty(), "invalid packet IDs: {bad:?}");
    a.assert_healthy();
}
