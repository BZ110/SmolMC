use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Minimal `ClientboundCommandsPacket` decoder per `network/protocol/game/ClientboundCommandsPacket.java`.
/// Decodes every node (`Entry`) strictly; returns root literal child names.
fn root_literal_commands(raw: &[u8]) -> Result<Vec<String>, String> {
    let mut r = Rd::new(raw);
    let n = r.varint().map_err(|e| e.to_string())?;
    let mut nodes: Vec<(u8, Vec<i32>, Option<String>)> = Vec::with_capacity(n.max(0) as usize);
    for idx in 0..n {
        let flags = r.u8().map_err(|e| e.to_string())?;
        let child_count = r.varint().map_err(|e| e.to_string())?;
        let mut children = Vec::with_capacity(child_count.max(0) as usize);
        for _ in 0..child_count {
            children.push(r.varint().map_err(|e| e.to_string())?);
        }
        if flags & 8 != 0 {
            let _redirect = r.varint().map_err(|e| e.to_string())?;
        }
        let kind = flags & 3;
        let name = match kind {
            0 => None, // TYPE_ROOT
            1 => Some(r.string().map_err(|e| e.to_string())?),
            2 => {
                let _arg_name = r.string().map_err(|e| e.to_string())?;
                let arg_type = r.varint().map_err(|e| e.to_string())?;
                // ArgumentTypeInfos (0=bool, 1=float, 2=double, 3=int, 4=long, 5=string, 6=entity, 31=score_holder).
                match arg_type {
                    1 => {
                        let b = r.u8().map_err(|e| e.to_string())?;
                        if b & 1 != 0 {
                            r.f32().map_err(|e| e.to_string())?;
                        }
                        if b & 2 != 0 {
                            r.f32().map_err(|e| e.to_string())?;
                        }
                    }
                    2 => {
                        let b = r.u8().map_err(|e| e.to_string())?;
                        if b & 1 != 0 {
                            r.f64().map_err(|e| e.to_string())?;
                        }
                        if b & 2 != 0 {
                            r.f64().map_err(|e| e.to_string())?;
                        }
                    }
                    3 => {
                        let b = r.u8().map_err(|e| e.to_string())?;
                        if b & 1 != 0 {
                            r.i32().map_err(|e| e.to_string())?;
                        }
                        if b & 2 != 0 {
                            r.i32().map_err(|e| e.to_string())?;
                        }
                    }
                    4 => {
                        let b = r.u8().map_err(|e| e.to_string())?;
                        if b & 1 != 0 {
                            r.i64().map_err(|e| e.to_string())?;
                        }
                        if b & 2 != 0 {
                            r.i64().map_err(|e| e.to_string())?;
                        }
                    }
                    5 => {
                        r.varint().map_err(|e| e.to_string())?;
                    }
                    6 | 31 => {
                        r.u8().map_err(|e| e.to_string())?;
                    }
                    // 43 = minecraft:time (i32 minTime); 44..=48 = resource_or_tag / resource_or_tag_key / resource / resource_key / resource_selector (Identifier)
                    43 => {
                        r.i32().map_err(|e| e.to_string())?;
                    }
                    44..=48 => {
                        r.identifier().map_err(|e| e.to_string())?;
                    }
                    _ => {} // SingletonArgumentInfo carries 0 bytes
                }
                if flags & 16 != 0 {
                    r.identifier().map_err(|e| e.to_string())?;
                }
                None
            }
            other => return Err(format!("node {idx} invalid type {other}")),
        };
        nodes.push((flags, children, name));
    }
    let root = r.varint().map_err(|e| e.to_string())? as usize;
    r.finish().map_err(|e| e.to_string())?;
    let (_, children, _) = nodes
        .get(root)
        .ok_or_else(|| "root index out of bounds".to_string())?;
    Ok(children
        .iter()
        .filter_map(|&cid| nodes.get(cid as usize).and_then(|n| n.2.clone()))
        .collect())
}

/// VANILLA: `commands/Commands.java` `sendCommands` -> `fillUsableCommands`:
/// only commands satisfying `node.canUse(player.createCommandSourceStack())`
/// are serialized in `ClientboundCommandsPacket`. Level-2 (`LEVEL_GAMEMASTERS`)
/// commands (`gamemode`, `give`, `tp`, `teleport`, `kill`, `clear`, `effect`,
/// `summon`, `time`, `weather`, `title`, `scoreboard`, `bossbar`) are excluded
/// for non-operator players.
/// EXPECT: decoding `cb::COMMANDS` received on join yields NO gamemaster command
///   literals at root level.
/// DETECTS: leaking operator commands in the command tree sent to survival players.
#[tokio::test(start_paused = true)]
async fn non_operator_command_tree_excludes_gamemaster_commands() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("NonOp").await;
    let raw = a
        .st()
        .events
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == vanilla::play_cb::COMMANDS => Some(e.raw.clone()),
            _ => None,
        })
        .expect("join must deliver ClientboundCommandsPacket");
    let literals = root_literal_commands(&raw).expect("valid ClientboundCommandsPacket");
    let op_only = [
        "gamemode",
        "give",
        "tp",
        "teleport",
        "kill",
        "clear",
        "effect",
        "summon",
        "time",
        "weather",
        "title",
        "scoreboard",
        "bossbar",
    ];
    let leaked: Vec<_> = op_only
        .iter()
        .filter(|&&c| literals.iter().any(|l| l == c))
        .copied()
        .collect();
    assert!(
        leaked.is_empty(),
        "non-op command tree leaked level-2 commands {leaked:?}; full root literals={literals:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `Commands.performCommand` + `LEVEL_GAMEMASTERS` on `GameModeCommand`,
/// `GiveCommand`, `TeleportCommand`, `KillCommand`, `ClearInventoryCommands`,
/// `EffectCommands`, `SummonCommand`, `TitleCommand`, `ScoreboardCommand`,
/// `BossBarCommands`: non-operators receive `command.unknown.command` and zero
/// side effects occur.
/// EXPECT: every listed operator command returns `command.unknown.command` and
///   leaves game mode, inventory, health, position, effects, and mob count unchanged.
/// DETECTS: unprivileged command execution or wrong rejection diagnostics.
#[tokio::test(start_paused = true)]
async fn non_operator_gamemaster_commands_are_all_rejected_without_side_effects() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("PlainUser").await;
    s.fixture_inventory(&a, &[(36, "stone", 5)]).await;
    let start_pos = a.position();
    let cmds = [
        "gamemode creative",
        "give @s diamond 1",
        "tp 10 64 10",
        "kill",
        "clear",
        "effect give @s speed 30 0",
        "summon cow",
        "title @s title \"hi\"",
        "scoreboard objectives list",
        "bossbar list",
    ];

    for cmd in cmds {
        let mark = a.mark();
        a.send(out::chat_command(cmd));
        s.tick(3).await;
        let ev = a.events_since(mark);
        let texts: Vec<_> = ev
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, .. } => Some(text.plain()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("command.unknown.command")),
            "/{cmd} for non-op must fail with command.unknown.command, got {texts:?}\n{}",
            fmt_events(&ev)
        );
    }

    let st = a.st();
    assert_eq!(st.game_mode, Some(0), "game mode must stay survival");
    assert_eq!(
        (st.inventory[36].name(), st.inventory[36].count),
        ("stone", 5),
        "inventory must be unchanged"
    );
    assert_eq!(
        st.health.map(|h| h.0),
        Some(20.0),
        "player must remain alive"
    );
    assert_eq!(st.position, Some(start_pos), "position must be unchanged");
    assert!(st.effects.is_empty(), "effects must remain empty");
    assert!(st.entities.is_empty(), "no mob should be summoned");
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.tryHandleChat` checks
/// `StringUtil.isAllowedChatCharacter` (forbids `§` `\u{00A7}` and control
/// chars) and disconnects with `multiplayer.disconnect.illegal_characters`.
/// `ServerboundChatPacket.STREAM_CODEC` caps `ByteBufCodecs.stringUtf8(256)`
/// (`ServerboundChatPacket.java:15`), rejecting > 256-char chat messages.
/// EXPECT: sending chat containing `§` disconnects with
///   `multiplayer.disconnect.illegal_characters`; sending 257 `'a'` chars closes/disconnects.
/// DETECTS: unvalidated `§` formatting injection or oversized chat acceptance.
#[tokio::test(start_paused = true)]
async fn chat_message_with_illegal_section_sign_disconnects() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Chatter").await;
    let mark = a.mark();
    a.send(out::chat("hello\u{00A7}a"));
    s.tick(3).await;
    let ev = a.events_since(mark);
    let has_dc = ev.iter().any(|e| match &e.pkt {
        Cb::Disconnect { reason } => reason
            .plain()
            .contains("multiplayer.disconnect.illegal_characters"),
        _ => false,
    });
    assert!(
        has_dc,
        "chat with section sign must disconnect with multiplayer.disconnect.illegal_characters; closed={:?}\n{}",
        a.st().closed,
        fmt_events(&ev)
    );
}

#[tokio::test(start_paused = true)]
async fn chat_message_exceeding_256_chars_is_rejected_by_disconnect() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("LongTalker").await;
    let mark = a.mark();
    let long_msg = "a".repeat(257);
    a.send(out::chat(&long_msg));
    s.tick(3).await;
    let ev = a.events_since(mark);
    let closed = a.st().closed.clone();
    assert!(
        closed.is_some() || ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. })),
        "257-char ServerboundChatPacket must be rejected/closed by server, got closed={closed:?}\n{}",
        fmt_events(&ev)
    );
}
