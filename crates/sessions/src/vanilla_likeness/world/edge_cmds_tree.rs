//! Command tree synchronisation per permission level (Awaiting validation).
//!
//! VANILLA: `commands/Commands.java` `sendCommands` / `fillUsableCommands`
//! / `COMMAND_NODE_INSPECTOR`; `network/protocol/game/ClientboundCommandsPacket.java`;
//! `commands/synchronization/{ArgumentTypeInfos,SuggestionProviders}.java`;
//! `server/permissions/{LevelBasedPermissionSet,PermissionLevel}.java`.
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeSet;

fn tree_or_panic(who: &str, ev: &[Event]) -> Tree {
    match last_tree(ev) {
        Some(Ok(t)) => t,
        Some(Err(e)) => panic!("{who}: ClientboundCommandsPacket failed vanilla decoding: {e}"),
        None => panic!("{who}: no ClientboundCommandsPacket received"),
    }
}

fn set(xs: &[&str]) -> BTreeSet<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

/// Asserts the exact level-0 (non-operator) tree shape; returns problems.
fn level0_problems(t: &Tree) -> Vec<String> {
    let mut p = Vec::new();
    let mut chk = |ok: bool, what: String| {
        if !ok {
            p.push(what)
        }
    };
    let n = &t.nodes;
    chk(
        n[t.root].kind() == 0,
        format!("root node type must be ROOT(0): {:?}", n[t.root]),
    );
    let roots = t.root_literals();
    chk(
        roots == set(LEVEL0_ROOTS),
        format!("root literals {roots:?} != level-0 set {LEVEL0_ROOTS:?}"),
    );
    // COMMAND_NODE_INSPECTOR.isRestricted: requirement fails for
    // PermissionSet.NO_PERMISSIONS. Every node usable at level 0 has no
    // requirement, so no node may carry FLAG_RESTRICTED.
    let restricted: Vec<_> = n
        .iter()
        .filter(|x| x.restricted())
        .map(|x| x.name.clone())
        .collect();
    chk(
        restricted.is_empty(),
        format!("level-0 nodes flagged restricted: {restricted:?}"),
    );
    let msg = t.path(&["msg"]);
    for alias in ["tell", "w"] {
        let a = t.path(&[alias]).map(|i| &n[i]);
        chk(
            a.is_some_and(|a| {
                a.redirect == msg && msg.is_some() && a.children.is_empty() && !a.executable()
            }),
            format!(
                "`{alias}` must be a non-executable leaf literal redirecting to `msg` (MsgCommand): {a:?}"
            ),
        );
    }
    let tm = t.path(&["tm"]).map(|i| &n[i]);
    chk(
        tm.is_some_and(|a| a.redirect.is_some() && a.redirect == t.path(&["teammsg"])),
        format!("`tm` must redirect to `teammsg` (TeamMsgCommand): {tm:?}"),
    );
    let targets = t.path(&["msg", "targets"]).map(|i| &n[i]);
    chk(
        targets.is_some_and(|a| {
            a.arg_type.as_deref() == Some("entity")
                && a.props == Props::Entity(2)
                && !a.executable()
        }),
        format!(
            "msg targets must be entity (players, multiple: flags 2), not executable: {targets:?}"
        ),
    );
    let message = t.path(&["msg", "targets", "message"]).map(|i| &n[i]);
    chk(
        message.is_some_and(|a| a.arg_type.as_deref() == Some("message") && a.executable()),
        format!("msg targets message must be an executable `message` argument: {message:?}"),
    );
    // RandomCommand: random -> value|roll -> range (int_range, executable);
    // `reset` and `sequence` require GAMEMASTERS and are filtered out.
    let random = t.path(&["random"]);
    chk(
        random.is_some_and(|r| t.child_names(r) == set(&["roll", "value"])),
        format!(
            "random children must be exactly {{roll, value}}: {:?}",
            random.map(|r| t.child_names(r))
        ),
    );
    for sub in ["value", "roll"] {
        let range = t.path(&["random", sub, "range"]).map(|i| &n[i]);
        chk(
            range.is_some_and(|a| {
                a.arg_type.as_deref() == Some("int_range")
                    && a.executable()
                    && a.children.is_empty()
            }),
            format!(
                "random {sub} range must be an executable int_range leaf (sequence filtered): {range:?}"
            ),
        );
    }
    // TriggerCommand: objective has custom suggestions → ask_server
    // (SuggestionProviders.getName of an unregistered provider).
    let obj = t.path(&["trigger", "objective"]).map(|i| &n[i]);
    chk(
        obj.is_some_and(|a| {
            a.arg_type.as_deref() == Some("objective")
                && a.executable()
                && a.suggestions.as_deref() == Some("minecraft:ask_server")
        }),
        format!("trigger objective: objective type, executable, minecraft:ask_server: {obj:?}"),
    );
    chk(
        t.path(&["trigger", "objective"]).map(|o| t.child_names(o)) == Some(set(&["add", "set"])),
        "trigger objective children must be {add, set}".into(),
    );
    for sub in ["add", "set"] {
        let v = t
            .path(&["trigger", "objective", sub, "value"])
            .map(|i| &n[i]);
        chk(
            v.is_some_and(|a| {
                a.arg_type.as_deref() == Some("integer")
                    && a.props
                        == (Props::Num {
                            min: None,
                            max: None,
                        })
                    && a.executable()
            }),
            format!("trigger {sub} value: unbounded integer (flags 0), executable: {v:?}"),
        );
    }
    let list = t.path(&["list"]).map(|i| &n[i]);
    chk(
        list.is_some_and(|a| a.executable()),
        format!("list executable: {list:?}"),
    );
    let uu = t.path(&["list", "uuids"]).map(|i| &n[i]);
    chk(
        uu.is_some_and(|a| a.kind() == 1 && a.executable()),
        format!("list uuids executable literal: {uu:?}"),
    );
    let help = t.path(&["help", "command"]).map(|i| &n[i]);
    chk(
        help.is_some_and(|a| a.arg_type.as_deref() == Some("string") && a.props == Props::Str(2)),
        format!("help command: greedy string (StringType ordinal 2): {help:?}"),
    );
    let me = t.path(&["me", "action"]).map(|i| &n[i]);
    chk(
        me.is_some_and(|a| a.arg_type.as_deref() == Some("message") && a.executable()),
        format!("me action: executable message: {me:?}"),
    );
    p
}

/// VANILLA: `Commands.sendCommands` builds a new root with
///   `fillUsableCommands(dispatcher.getRoot(), root, player.createCommandSourceStack(), ...)`,
///   keeping only children with `child.canUse(source)`; a non-operator's
///   permissions are `LevelBasedPermissionSet.ALL`, which fails every
///   `PermissionCheck.Require(HasCommandLevel(>= MODERATORS))`.
///   `ClientboundCommandsPacket.createEntry` sets FLAG_REDIRECT (8) with the
///   redirect target index, FLAG_EXECUTABLE (4) for nodes with a command,
///   FLAG_CUSTOM_SUGGESTIONS (16) + identifier, FLAG_RESTRICTED (32) when the
///   requirement fails for `PermissionSet.NO_PERMISSIONS`.
/// EXPECT: the join tree's root literals are exactly
///   {help, list, me, msg, random, teammsg, tell, tm, trigger, w}; no node is
///   restricted; `tell`/`w` are leaves redirecting to `msg`, `tm` to
///   `teammsg`; `random` keeps only value/roll → range (no `reset`, no
///   `sequence`); argument types/properties/suggestion ids as listed.
/// DETECTS: leaked operator commands, missing level-0 commands, flattened
///   aliases instead of redirects, wrong argument serializers, unfiltered
///   permission-gated sub-nodes.
async fn level0_tree(b: &Backend) {
    let a = b.join("TreeZero").await;
    idle(b, 3).await;
    let ev = a.events_since(0);
    let t = tree_or_panic("TreeZero", &ev);
    let p = level0_problems(&t);
    assert!(
        p.is_empty(),
        "level-0 command tree deviations:\n  {}",
        p.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: as above with the operator's `LevelBasedPermissionSet.OWNER`
///   (`op-permission-level` default 4, `DedicatedServerProperties`); every
///   dispatcher root of `new Commands(DEDICATED, ...)` passes. Specific
///   nodes: `SummonCommand` entity = `resource` of `minecraft:entity_type`
///   with `SuggestionProviders.SUMMONABLE_ENTITIES`;
///   `PlaySoundCommand` sound = `resource_location` with `AVAILABLE_SOUNDS`;
///   `TickCommand` rate = float [1.0, 10000.0], step time = `time` min 1;
///   `ExecuteCommand` `run` redirects to the root, `as targets` forks to the
///   `execute` node; `TeleportCommand` `tp` and `ExperienceCommand` `xp`
///   redirect; `GameRules.registerInteger` bounds (random_tick_speed min 0,
///   max_snow_accumulation_height [0, 8]); `max_minecart_speed` needs
///   `FeatureFlags.MINECART_IMPROVEMENTS` and is absent; `random reset` and
///   `random value range sequence` carry FLAG_RESTRICTED.
/// EXPECT: root literal set == OWNER_ROOTS (ignoring `jfr`), and every node
///   property above.
/// LIMITS: `jfr` presence depends on `JvmProfiler.isAvailable()` and is not
///   asserted. Child order is brigadier's and is not asserted.
/// DETECTS: missing operator commands, wrong restricted flags, wrong
///   redirect targets (fork vs root), wrong numeric bounds on the wire.
async fn owner_tree(b: &Backend) {
    let a = b.join("TreeOwner").await;
    let mark = a.mark();
    op(b, &a).await;
    idle(b, 3).await;
    let t = tree_or_panic("TreeOwner", &a.events_since(mark));
    let n = &t.nodes;
    let mut p = Vec::new();
    let mut chk = |ok: bool, what: String| {
        if !ok {
            p.push(what)
        }
    };
    let mut roots = t.root_literals();
    roots.remove("jfr");
    let want = set(OWNER_ROOTS);
    let missing: Vec<_> = want.difference(&roots).collect();
    let extra: Vec<_> = roots.difference(&want).collect();
    chk(
        missing.is_empty() && extra.is_empty(),
        format!("owner root literals: missing {missing:?}, unexpected {extra:?}"),
    );
    let flag = |path: &[&str]| t.path(path).map(|i| n[i].restricted());
    chk(
        flag(&["gamemode"]) == Some(true),
        "gamemode literal must be FLAG_RESTRICTED".into(),
    );
    chk(
        flag(&["list"]) == Some(false),
        "list literal must not be restricted".into(),
    );
    chk(
        flag(&["random", "reset"]) == Some(true),
        "random reset must be restricted".into(),
    );
    chk(
        flag(&["random"]) == Some(false),
        "random root literal is LEVEL_ALL (not restricted)".into(),
    );
    let seq = t
        .path(&["random", "value", "range", "sequence"])
        .map(|i| &n[i]);
    chk(
        seq.is_some_and(|s| {
            s.restricted()
                && s.arg_type.as_deref() == Some("resource_location")
                && s.suggestions.as_deref() == Some("minecraft:ask_server")
        }),
        format!("random value range sequence: restricted resource_location, ask_server: {seq:?}"),
    );
    let tp = t.path(&["tp"]).map(|i| &n[i]);
    chk(
        tp.is_some_and(|x| x.redirect.is_some() && x.redirect == t.path(&["teleport"])),
        format!("tp must redirect to teleport: {tp:?}"),
    );
    let xp = t.path(&["xp"]).map(|i| &n[i]);
    chk(
        xp.is_some_and(|x| x.redirect.is_some() && x.redirect == t.path(&["experience"])),
        format!("xp must redirect to experience: {xp:?}"),
    );
    let run = t.path(&["execute", "run"]).map(|i| &n[i]);
    chk(
        run.is_some_and(|x| x.redirect == Some(t.root)),
        format!(
            "execute run must redirect to the root node {}: {run:?}",
            t.root
        ),
    );
    let as_t = t.path(&["execute", "as", "targets"]).map(|i| &n[i]);
    chk(
        as_t.is_some_and(|x| {
            x.redirect.is_some()
                && x.redirect == t.path(&["execute"])
                && x.props == Props::Entity(0)
        }),
        format!("execute as targets: entities (flags 0) forking to `execute`: {as_t:?}"),
    );
    let summon = t.path(&["summon", "entity"]).map(|i| &n[i]);
    chk(
        summon.is_some_and(|x| {
            x.arg_type.as_deref() == Some("resource")
                && x.props == Props::Registry("minecraft:entity_type".into())
                && x.suggestions.as_deref() == Some("minecraft:summonable_entities")
        }),
        format!("summon entity: resource(entity_type) + summonable_entities: {summon:?}"),
    );
    let sound = t.path(&["playsound", "sound"]).map(|i| &n[i]);
    chk(
        sound.is_some_and(|x| x.suggestions.as_deref() == Some("minecraft:available_sounds")),
        format!("playsound sound: available_sounds: {sound:?}"),
    );
    let rate = t.path(&["tick", "rate", "rate"]).map(|i| &n[i]);
    chk(
        rate.is_some_and(|x| {
            x.arg_type.as_deref() == Some("float")
                && x.props
                    == (Props::Num {
                        min: Some(1.0),
                        max: Some(10000.0),
                    })
        }),
        format!("tick rate: float [1.0, 10000.0]: {rate:?}"),
    );
    let step = t.path(&["tick", "step", "time"]).map(|i| &n[i]);
    chk(
        step.is_some_and(|x| x.props == Props::Time(1)),
        format!("tick step time: time min 1: {step:?}"),
    );
    let rts = t
        .path(&["gamerule", "random_tick_speed", "value"])
        .map(|i| &n[i]);
    chk(
        rts.is_some_and(|x| {
            x.props
                == (Props::Num {
                    min: Some(0.0),
                    max: None,
                })
        }),
        format!("gamerule random_tick_speed: integer min 0: {rts:?}"),
    );
    let snow = t
        .path(&["gamerule", "max_snow_accumulation_height", "value"])
        .map(|i| &n[i]);
    chk(
        snow.is_some_and(|x| {
            x.props
                == (Props::Num {
                    min: Some(0.0),
                    max: Some(8.0),
                })
        }),
        format!("gamerule max_snow_accumulation_height: integer [0, 8]: {snow:?}"),
    );
    let pvp = t
        .path(&["gamerule", "minecraft:pvp", "value"])
        .map(|i| &n[i]);
    chk(
        pvp.is_some_and(|x| x.arg_type.as_deref() == Some("bool")),
        format!("gamerule minecraft:pvp (qualified literal) value: bool: {pvp:?}"),
    );
    chk(
        t.path(&["gamerule", "max_minecart_speed"]).is_none(),
        "gamerule max_minecart_speed requires minecart_improvements and must be absent".into(),
    );
    assert!(
        p.is_empty(),
        "owner command tree deviations:\n  {}",
        p.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `OpCommand.opPlayers` → `PlayerList.op` → `sendPlayerPermissionLevel`
///   (EntityEvent 24 + level for owners = 28, then `Commands.sendCommands`);
///   `DeOpCommands.deopPlayers` → `PlayerList.deop` → same path with
///   `PERMISSION_LEVEL_ALL` = 24 and a freshly filtered tree.
/// EXPECT: after `/op Demoted` the target's newest tree has the owner root
///   set; after `/deop Demoted` it receives EntityEvent 24 and a tree whose
///   shape equals the level-0 tree exactly.
/// DETECTS: stale operator trees after deop, deop without tree resend.
async fn deop_resends_level0_tree(b: &Backend) {
    let admin = b.join("TreeAdmin").await;
    let target = b.join("Demoted").await;
    op(b, &admin).await;
    let tid = target.entity();
    let m1 = target.mark();
    run_key(b, &admin, "op Demoted", "commands.op.success").await;
    let ev = wait_events(b, &target, m1, 10, "op tree", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 28 } if id == tid))
            && ev.iter().any(|e| e.id == vanilla::play_cb::COMMANDS)
    })
    .await;
    let opt = tree_or_panic("Demoted (op)", &ev);
    assert!(
        opt.root_literals().contains("gamemode"),
        "opped target tree must contain gamemode"
    );
    let m2 = target.mark();
    run_key(b, &admin, "deop Demoted", "commands.deop.success").await;
    let ev = wait_events(
        b,
        &target,
        m2,
        10,
        "deop EntityEvent 24 then Commands",
        |ev| {
            ev.iter()
                .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 24 } if id == tid))
                .is_some_and(|i| {
                    ev[i + 1..]
                        .iter()
                        .any(|e| e.id == vanilla::play_cb::COMMANDS)
                })
        },
    )
    .await;
    let t = tree_or_panic("Demoted (deop)", &ev);
    let p = level0_problems(&t);
    assert!(
        p.is_empty(),
        "tree after deop must be the level-0 tree:\n  {}",
        p.join("\n  ")
    );
    admin.assert_healthy();
    target.assert_healthy();
}

dual! {
    level0_join_tree_is_exact_and_unrestricted => level0_tree();
    owner_tree_has_dedicated_roots_flags_redirects_and_bounds => owner_tree();
    deop_resends_tree_equal_to_level0_tree => deop_resends_level0_tree();
}
