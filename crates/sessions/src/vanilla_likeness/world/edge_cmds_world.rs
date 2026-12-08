//! World-management commands: setworldspawn, spawnpoint, defaultgamemode,
//! difficulty, gamemode feedback routing, seed, forceload, kill, list uuids
//! (Awaiting validation).
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// `ClientboundSetDefaultSpawnPositionPacket` = `LevelData.RespawnData.STREAM_CODEC`:
/// `GlobalPos` (dimension identifier, BlockPos long), FLOAT yaw, FLOAT pitch.
fn spawn_packets(ev: &[Event]) -> Vec<(String, [i32; 3], f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DefaultSpawn { raw } => {
                let mut r = Rd::new(raw);
                let d = r.identifier().ok()?;
                let p = r.block_pos().ok()?;
                let y = r.f32().ok()?;
                let x = r.f32().ok()?;
                r.finish().ok()?;
                Some((d, p, y, x))
            }
            _ => None,
        })
        .collect()
}

fn fargs(t: &crate::vanilla_likeness::harness::codec::Text) -> Vec<String> {
    args_of(t).iter().map(flat).collect()
}

/// VANILLA: `server/commands/SetWorldSpawnCommand.java` `setSpawn`:
///   `RespawnData.of(dim, pos, yaw, pitch)` (`world/level/storage/LevelData.java`:
///   `Mth.wrapDegrees(yaw)`, `Mth.clamp(pitch, -90, 90)`), then
///   `commands.setworldspawn.success` [x, y, z, yaw, pitch, dimension id]
///   (broadcast feedback). `MinecraftServer.setRespawnData` broadcasts
///   `ClientboundSetDefaultSpawnPositionPacket` to ALL players only when the
///   data changed. `RotationArgument` parses yaw then pitch; `~` is relative
///   to the source rotation. No-arg form: `BlockPos.containing(source pos)`
///   with zero rotation. `Mth.wrapDegrees(180) = -180`.
/// EXPECT: rows below for feedback args and the packet seen by a non-op
///   observer; an identical repeat gives the success message and NO packet.
/// DETECTS: unwrapped yaw / unclamped pitch, packet only to the caller,
///   resend on unchanged data, missing dimension argument.
async fn setworldspawn_rotation(b: &Backend) {
    let a = b.join("SpawnSetter").await;
    let o = b.join("SpawnWatcher").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    let rows: &[(&str, [i32; 3], f32, f32, bool)] = &[
        ("setworldspawn 4 70 -3", [4, 70, -3], 0.0, 0.0, true),
        ("setworldspawn 4 70 -3", [4, 70, -3], 0.0, 0.0, false),
        (
            "setworldspawn 4 70 -3 370 100",
            [4, 70, -3],
            10.0,
            90.0,
            true,
        ),
        (
            "setworldspawn 4 70 -3 180 -90.5",
            [4, 70, -3],
            -180.0,
            -90.0,
            true,
        ),
        (
            "setworldspawn 4 70 -3 -180 -90",
            [4, 70, -3],
            -180.0,
            -90.0,
            false,
        ),
        ("setworldspawn 4 70 -3 ~10 ~", [4, 70, -3], 10.0, 0.0, true),
        ("setworldspawn", [0, 64, 0], 0.0, 0.0, true),
    ];
    for &(cmd, pos, yaw, pitch, packet) in rows {
        let om = o.mark();
        let t = expect_key(b, &a, cmd, "commands.setworldspawn.success").await;
        let args = args_of(&t);
        let got = (
            args.iter().take(3).map(int_arg).collect::<Vec<_>>(),
            args.get(3).and_then(float_arg),
            args.get(4).and_then(float_arg),
            args.get(5).map(flat),
        );
        assert_eq!(
            got,
            (
                pos.iter().map(|&v| Some(v as i64)).collect::<Vec<_>>(),
                Some(yaw as f64),
                Some(pitch as f64),
                Some("minecraft:overworld".to_string())
            ),
            "/{cmd}: feedback args {:?}",
            t.0
        );
        idle(b, 3).await;
        let seen = spawn_packets(&o.events_since(om));
        if packet {
            assert_eq!(
                seen,
                vec![("minecraft:overworld".to_string(), pos, yaw, pitch)],
                "/{cmd}: exactly one SetDefaultSpawnPosition to the observer"
            );
        } else {
            assert!(
                seen.is_empty(),
                "/{cmd}: unchanged RespawnData must not resend: {seen:?}"
            );
        }
        assert!(
            msgs(&o.events_since(om)).is_empty(),
            "/{cmd}: non-op observer gets no feedback"
        );
    }
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `server/commands/SetSpawnCommand.java`: yaw `Mth.wrapDegrees`,
///   pitch `Mth.clamp(-90, 90)`; `CommandResponseTracker` → one target:
///   `commands.spawnpoint.success.single` [x, y, z, yaw, pitch, dimension,
///   display name], several: `.multiple` [..., count];
///   `BlockPosArgument.getSpawnablePos` → `argument.pos.outofbounds`;
///   `EntityArgument.getPlayers` empty → `argument.entity.notfound.player`.
///   No-arg form uses `BlockPos.containing(source position)`.
/// EXPECT: rows below; the non-op second player receives no message.
/// DETECTS: per-target spam instead of one multiple message, unwrapped
///   angles, missing bounds check.
async fn spawnpoint_feedback(b: &Backend) {
    let a = b.join("SpawnOp").await;
    let o = b.join("SpawnPeer").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    let om = o.mark();
    let t = expect_key(b, &a, "spawnpoint", "commands.spawnpoint.success.single").await;
    assert_eq!(
        fargs(&t),
        [
            "0",
            "64",
            "0",
            "0.0",
            "0.0",
            "minecraft:overworld",
            "SpawnOp"
        ],
        "self spawnpoint args"
    );
    let t = expect_key(
        b,
        &a,
        "spawnpoint @a 1 64 1 400 -100",
        "commands.spawnpoint.success.multiple",
    )
    .await;
    assert_eq!(
        fargs(&t),
        ["1", "64", "1", "40.0", "-90.0", "minecraft:overworld", "2"],
        "multiple spawnpoint args (yaw 400 → 40, pitch -100 → -90)"
    );
    exec_error(
        b,
        &a,
        "spawnpoint SpawnPeer 30000000 64 0",
        "argument.pos.outofbounds",
    )
    .await;
    exec_error(
        b,
        &a,
        "spawnpoint @a[name=Nobody]",
        "argument.entity.notfound.player",
    )
    .await;
    assert!(
        msgs(&o.events_since(om)).is_empty(),
        "non-op peer must receive no feedback"
    );
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `server/commands/DefaultGameModeCommands.java` `setMode`:
///   `setDefaultGameType` then `enforceGameTypeForPlayers(getForcedGameType())`
///   — `DedicatedServer.getForcedGameType` is null unless `force-gamemode`
///   (default false) — and ALWAYS `commands.defaultgamemode.success`
///   [`gameMode.<name>`]; there is no "already set" failure.
/// EXPECT: two identical `/defaultgamemode creative` both succeed; no online
///   player (caller or peer) receives a CHANGE_GAME_MODE GameEvent.
/// DETECTS: online players switched without force-gamemode, a spurious
///   "same value" failure.
async fn defaultgamemode_no_force(b: &Backend) {
    let a = b.join("DefaultOp").await;
    let o = b.join("DefaultPeer").await;
    op(b, &a).await;
    let (am, om) = (a.mark(), o.mark());
    for _ in 0..2 {
        let t = expect_key(
            b,
            &a,
            "defaultgamemode creative",
            "commands.defaultgamemode.success",
        )
        .await;
        assert_eq!(fargs(&t), ["gameMode.creative"]);
    }
    idle(b, 5).await;
    assert!(
        game_mode_events(&a.events_since(am)).is_empty(),
        "caller game mode must not change"
    );
    assert!(
        game_mode_events(&o.events_since(om)).is_empty(),
        "peer game mode must not change"
    );
    expect_key(
        b,
        &a,
        "defaultgamemode survival",
        "commands.defaultgamemode.success",
    )
    .await;
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `server/commands/DifficultyCommand.java`: bare `/difficulty` →
///   `commands.difficulty.query` [`options.difficulty.<key>`] (not
///   broadcast); setting the current value → `ERROR_ALREADY_SAME_DIFFICULTY`
///   `commands.difficulty.failure` [display name]; otherwise
///   `MinecraftServer.setDifficulty(d, true)` → `sendDifficultyUpdate`
///   (`ClientboundChangeDifficultyPacket` to every player) and
///   `commands.difficulty.success`. Dedicated default is EASY
///   (`DedicatedServerProperties`).
/// EXPECT: query easy; `easy` fails; `hard` succeeds and the non-op peer gets
///   ChangeDifficulty(3, unlocked); `hard` again fails.
/// DETECTS: silent success on same value, difficulty not broadcast.
async fn difficulty_query_same_and_broadcast(b: &Backend) {
    let a = b.join("DiffOp").await;
    let o = b.join("DiffPeer").await;
    op(b, &a).await;
    let t = expect_key(b, &a, "difficulty", "commands.difficulty.query").await;
    assert_eq!(fargs(&t), ["options.difficulty.easy"]);
    let t = exec_error(b, &a, "difficulty easy", "commands.difficulty.failure").await;
    assert_eq!(fargs(&t), ["options.difficulty.easy"]);
    let om = o.mark();
    let t = expect_key(b, &a, "difficulty hard", "commands.difficulty.success").await;
    assert_eq!(fargs(&t), ["options.difficulty.hard"]);
    let ev = wait_events(b, &o, om, 10, "peer ChangeDifficulty", |ev| {
        ev.iter()
            .any(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY)
    })
    .await;
    let raw = ev
        .iter()
        .find(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY)
        .map(|e| e.raw.clone())
        .unwrap();
    assert_eq!(raw, vec![3, 0], "ChangeDifficulty(HARD=3, locked=false)");
    exec_error(b, &a, "difficulty hard", "commands.difficulty.failure").await;
    a.assert_healthy();
    o.assert_healthy();
}

fn admin_echo(ev: &[Event], key: &str) -> bool {
    msgs(ev).iter().any(|t| {
        key_of(t).as_deref() == Some("chat.type.admin")
            && t.0.get("color").and_then(Nbt::as_str) == Some("gray")
            && bool_field(&t.0, "italic") == Some(true)
            && args_of(t)
                .get(1)
                .map(flat)
                .is_some_and(|m| m.starts_with(key))
    })
}

/// VANILLA: `server/commands/GameModeCommand.java` `setGameMode`: only when
///   `ServerPlayer.setGameMode` changes the mode; self → `commands.gamemode.success.self`
///   [`gameMode.<m>`]; other → target gets `gameMode.changed` [mode] (only
///   while `send_command_feedback`) and the source `success.other` [name, mode];
///   an unchanged mode sends nothing at all. `CommandSourceStack.sendSuccess`
///   (285-301): to the source only if `acceptsSuccess` (player:
///   `send_command_feedback`), `broadcastToAdmins` → other OPS get
///   `chat.type.admin` [source name, message] GRAY ITALIC while
///   `send_command_feedback`. `ServerPlayer.setGameMode` sends GameEvent
///   CHANGE_GAME_MODE(3) with the mode id (survival 0, creative 1, adventure
///   2, spectator 3). `GameRuleCommand.setRule` sets the rule BEFORE its own
///   `sendSuccess`, so turning feedback off is itself silent and turning it
///   on is reported. Failures always reach the source (`acceptsFailure`).
/// EXPECT: the message/GameEvent matrix asserted step by step below.
/// DETECTS: feedback to non-ops, missing admin echo, messages for no-op mode
///   changes, feedback despite `send_command_feedback=false`.
async fn gamemode_feedback_matrix(b: &Backend) {
    let a = b.join("ModeOp").await;
    let c = b.join("ModeAdmin").await;
    let p = b.join("ModePlain").await;
    op(b, &a).await;
    op(b, &c).await;
    idle(b, 3).await;
    let marks = |xs: &[&Client]| xs.iter().map(|x| x.mark()).collect::<Vec<_>>();

    let m = marks(&[&a, &c, &p]);
    let t = expect_key(b, &a, "gamemode creative", "commands.gamemode.success.self").await;
    assert_eq!(fargs(&t), ["gameMode.creative"]);
    wait_events(b, &c, m[1], 10, "admin echo of self change", |ev| {
        admin_echo(ev, "commands.gamemode.success.self")
    })
    .await;
    idle(b, 3).await;
    assert_eq!(
        game_mode_events(&a.events_since(m[0])),
        vec![1.0],
        "caller GameEvent(3, 1)"
    );
    assert!(
        msgs(&p.events_since(m[2])).is_empty(),
        "non-op gets nothing"
    );

    let m = marks(&[&a, &c, &p]);
    run_idle(b, &a, "gamemode creative", 6).await;
    for (who, x, mk) in [
        ("caller", &a, m[0]),
        ("admin", &c, m[1]),
        ("plain", &p, m[2]),
    ] {
        let ev = x.events_since(mk);
        assert!(
            msgs(&ev).is_empty() && game_mode_events(&ev).is_empty(),
            "unchanged mode: {who} must receive nothing:\n{}",
            fmt_events(&ev)
        );
    }

    let m = marks(&[&a, &c, &p]);
    let t = expect_key(
        b,
        &a,
        "gamemode adventure ModePlain",
        "commands.gamemode.success.other",
    )
    .await;
    assert_eq!(fargs(&t), ["ModePlain", "gameMode.adventure"]);
    let ev = wait_events(b, &p, m[2], 10, "target gameMode.changed", |ev| {
        msgs(ev)
            .iter()
            .any(|t| key_of(t).as_deref() == Some("gameMode.changed"))
    })
    .await;
    let pt = msgs(&ev);
    assert_eq!(pt.len(), 1, "target: one message:\n{}", show(&pt));
    assert_eq!(fargs(&pt[0]), ["gameMode.adventure"]);
    assert_eq!(game_mode_events(&ev), vec![2.0], "target GameEvent(3, 2)");
    wait_events(b, &c, m[1], 10, "admin echo of other change", |ev| {
        admin_echo(ev, "commands.gamemode.success.other")
    })
    .await;

    let m = marks(&[&a, &c, &p]);
    run_idle(b, &a, "gamerule send_command_feedback false", 6).await;
    assert!(
        msgs(&a.events_since(m[0])).is_empty(),
        "feedback off: the set itself is silent"
    );
    assert!(
        msgs(&c.events_since(m[1])).is_empty(),
        "feedback off: no admin echo"
    );

    let m = marks(&[&a, &c, &p]);
    let ev = run_idle(b, &a, "gamemode spectator ModePlain", 6).await;
    assert!(msgs(&ev).is_empty(), "feedback off: caller gets no success");
    let pev = wait_events(b, &p, m[2], 10, "target GameEvent spectator", |ev| {
        !game_mode_events(ev).is_empty()
    })
    .await;
    assert_eq!(game_mode_events(&pev), vec![3.0], "target GameEvent(3, 3)");
    assert!(msgs(&pev).is_empty(), "feedback off: no gameMode.changed");
    assert!(
        msgs(&c.events_since(m[1])).is_empty(),
        "feedback off: no admin echo"
    );
    exec_error(
        b,
        &a,
        "gamemode creative Nobody",
        "argument.entity.notfound.player",
    )
    .await;

    let m = marks(&[&a, &c]);
    let t = expect_key(
        b,
        &a,
        "gamerule send_command_feedback true",
        "commands.gamerule.set",
    )
    .await;
    assert_eq!(fargs(&t), ["send_command_feedback", "true"]);
    wait_events(b, &c, m[1], 10, "admin echo of gamerule set", |ev| {
        admin_echo(ev, "commands.gamerule.set")
    })
    .await;
    a.assert_healthy();
    c.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: `server/commands/SeedCommand.java`: `commands.seed.success`
///   [`ComponentUtils.copyOnClickText(String.valueOf(seed))`] =
///   `chat.square_brackets` [literal seed, GREEN, click `copy_to_clipboard`
///   value = seed, hover `show_text` `chat.copy.click`, insertion = seed];
///   not broadcast.
/// EXPECT: that exact structure; the seed text parses as an i64 and is
///   identical on a second query.
/// DETECTS: plain-text seed, missing copy/hover/insertion, unstable seed.
async fn seed_copy_component(b: &Backend) {
    let a = b.join("SeedOp").await;
    op(b, &a).await;
    let mut seen = Vec::new();
    for _ in 0..2 {
        let t = expect_key(b, &a, "seed", "commands.seed.success").await;
        let args = args_of(&t);
        assert_eq!(args.len(), 1, "seed arity {:?}", t.0);
        let br = &args[0];
        assert_eq!(
            str_field(br, "translate"),
            Some("chat.square_brackets"),
            "{br:?}"
        );
        let inner = match br.get("with") {
            Some(Nbt::List(v)) if v.len() == 1 => unwrap(&v[0]).clone(),
            _ => panic!("square brackets arg: {br:?}"),
        };
        let s = str_field(&inner, "text").expect("seed literal").to_string();
        assert!(s.parse::<i64>().is_ok(), "seed text must be a long: {s}");
        assert_eq!(str_field(&inner, "color"), Some("green"));
        assert_eq!(str_field(&inner, "insertion"), Some(s.as_str()));
        let click = inner.get("click_event").expect("click_event");
        assert_eq!(str_field(click, "action"), Some("copy_to_clipboard"));
        assert_eq!(str_field(click, "value"), Some(s.as_str()));
        let hover = inner.get("hover_event").expect("hover_event");
        assert_eq!(str_field(hover, "action"), Some("show_text"));
        assert_eq!(
            hover.get("value").map(flat).as_deref(),
            Some("chat.copy.click")
        );
        seen.push(s);
    }
    assert_eq!(seen[0], seen[1], "seed must be stable");
    a.assert_healthy();
}

/// VANILLA: `server/commands/ForceLoadCommand.java`: `changeForceLoad`
///   bounds [-30000000, 30000000) → `argument.pos.outofworld`; chunk count
///   (inclusive section range product) > 256 → `commands.forceload.toobig`
///   [256, count]; `CommandResponseTracker` with NON_ZERO counting: zero
///   changed → `added.failure` / `removed.failure`, one changed → `.single`
///   [that chunk, dim], more → `.multiple` [changed count, dim, min, max];
///   `queryForceLoad` → `query.success` or execution error `query.failure`
///   [chunk, dim]; `listForceLoad` → `list.single` [dim, list] /
///   `list.multiple` [n, dim, ", "-joined chunks sorted by packed long] /
///   `sendFailure(added.none [dim])`; `remove all` → `removed.all` [dim].
///   `ChunkPos.toString` = "[x, z]"; `SectionPos.blockToSectionCoord`
///   floors (block -1 → chunk -1).
/// EXPECT: the row sequence below, each with its exact arguments.
/// DETECTS: off-by-one 256 limit, counting already-forced chunks as
///   changes, wrong single/multiple choice, wrong bounds, list order.
async fn forceload_lifecycle(b: &Backend) {
    let a = b.join("LoadOp").await;
    op(b, &a).await;
    let ow = "minecraft:overworld";
    let none = exec_error(b, &a, "forceload query", "commands.forceload.added.none").await;
    assert_eq!(fargs(&none), [ow]);
    let ok: &[(&str, &str, &[&str])] = &[
        (
            "forceload add 0 0",
            "commands.forceload.added.single",
            &["[0, 0]", ow],
        ),
        (
            "forceload add 0 0 31 0",
            "commands.forceload.added.single",
            &["[1, 0]", ow],
        ),
        (
            "forceload query 16 0",
            "commands.forceload.query.success",
            &["[1, 0]", ow],
        ),
        (
            "forceload query",
            "commands.forceload.list.multiple",
            &["2", ow, "[0, 0], [1, 0]"],
        ),
        (
            "forceload remove 0 0 255 255",
            "commands.forceload.removed.multiple",
            &["2", ow, "[0, 0]", "[15, 15]"],
        ),
        (
            "forceload add -1 -1",
            "commands.forceload.added.single",
            &["[-1, -1]", ow],
        ),
        (
            "forceload query",
            "commands.forceload.list.single",
            &[ow, "[-1, -1]"],
        ),
        (
            "forceload remove all",
            "commands.forceload.removed.all",
            &[ow],
        ),
    ];
    let err: &[(&str, &str, &[&str])] = &[
        (
            "forceload add -1 -1",
            "commands.forceload.added.failure",
            &[],
        ),
        (
            "forceload query 32 0",
            "commands.forceload.query.failure",
            &["[2, 0]", ow],
        ),
        (
            "forceload add 0 0 256 255",
            "commands.forceload.toobig",
            &["256", "272"],
        ),
        (
            "forceload add 0 0 255 256",
            "commands.forceload.toobig",
            &["256", "272"],
        ),
        (
            "forceload remove 0 0",
            "commands.forceload.removed.failure",
            &[],
        ),
        (
            "forceload remove 29999999 -30000000",
            "commands.forceload.removed.failure",
            &[],
        ),
        (
            "forceload remove 30000000 0",
            "argument.pos.outofworld",
            &[],
        ),
        (
            "forceload remove 0 -30000001",
            "argument.pos.outofworld",
            &[],
        ),
    ];
    let mut bad = Vec::new();
    for (i, &(cmd, key, want)) in ok.iter().enumerate() {
        let t = expect_key(b, &a, cmd, key).await;
        if fargs(&t) != want {
            bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&t)));
        }
        // Interleave the error rows that depend on this state.
        let errs: &[usize] = match i {
            0 => &[],
            1 => &[1],
            3 => &[2, 3],
            4 => &[4, 5, 6, 7],
            5 => &[0],
            _ => &[],
        };
        for &j in errs {
            let (ec, ek, ew) = err[j];
            let t = exec_error(b, &a, ec, ek).await;
            if fargs(&t) != ew {
                bad.push(format!("/{ec}: {ek} {:?}, want {ew:?}", fargs(&t)));
            }
        }
    }
    exec_error(b, &a, "forceload query", "commands.forceload.added.none").await;
    assert!(
        bad.is_empty(),
        "forceload deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/KillCommand.java` + `EntityArgument.getEntities`
///   (empty → `argument.entity.notfound.entity`, execution error);
///   `CommandResponseTracker` → one victim `commands.kill.success.single`
///   [display name], more `.multiple` [count]; bare `/kill` kills the
///   source entity.
/// EXPECT: no cow → notfound; nearest tagged marker → single [k1]; the other
///   two → multiple [2]; again → notfound; bare kill → single [KillOp] and
///   the caller's health reaches 0.
/// DETECTS: success reported for zero victims, per-victim messages.
async fn kill_variants(b: &Backend) {
    let a = b.join("KillOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    exec_error(
        b,
        &a,
        "kill @e[type=minecraft:cow]",
        "argument.entity.notfound.entity",
    )
    .await;
    for (x, n) in [(3, "k1"), (4, "k2"), (5, "k3")] {
        expect_key(
            b,
            &a,
            &format!("summon minecraft:marker {x} 64 0 {{Tags:[\"k\"],CustomName:\"{n}\"}}"),
            "commands.summon.success",
        )
        .await;
    }
    let t = expect_key(
        b,
        &a,
        "kill @e[tag=k,sort=nearest,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    assert_eq!(fargs(&t), ["k1"]);
    let t = expect_key(b, &a, "kill @e[tag=k]", "commands.kill.success.multiple").await;
    assert_eq!(fargs(&t), ["2"]);
    exec_error(b, &a, "kill @e[tag=k]", "argument.entity.notfound.entity").await;
    let t = expect_key(b, &a, "kill", "commands.kill.success.single").await;
    assert_eq!(fargs(&t), ["KillOp"]);
    wait_events(b, &a, 0, 10, "caller health 0", |ev| {
        ev.iter().rev().find_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        }) == Some(0.0)
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/ListPlayersCommand.java` `listPlayersWithUuids`
///   (LEVEL_ALL): `commands.list.players` [count, max players (dedicated
///   default 20), `ComponentUtils.formatList(players, f)`] where f =
///   `commands.list.nameAndId` [name, literal UUID string]; one player → the
///   single formatted component; several → empty parent joined by the GRAY
///   literal ", " (`DEFAULT_SEPARATOR`) in `PlayerList.getPlayers` order.
/// EXPECT: alone → [1, 20, nameAndId(ListOne)]; after a second join →
///   [2, 20, nameAndId(ListOne) ", " nameAndId(ListTwo)] with each client's
///   own offline UUID.
/// DETECTS: `list uuids` unavailable to non-ops, UUID format, separator,
///   max-players value.
async fn list_uuids_nonop(b: &Backend) {
    let a = b.join("ListOne").await;
    idle(b, 3).await;
    let ua = uuid_string(a.uuid());
    let t = expect_key(b, &a, "list uuids", "commands.list.players").await;
    let args = args_of(&t);
    assert_eq!(args.len(), 3, "{:?}", t.0);
    assert_eq!(
        (int_arg(&args[0]), int_arg(&args[1])),
        (Some(1), Some(20)),
        "count, max"
    );
    assert_eq!(
        str_field(&args[2], "translate"),
        Some("commands.list.nameAndId")
    );
    assert_eq!(
        flat(&args[2]),
        format!("commands.list.nameAndId[ListOne,{ua}]")
    );
    let c = b.join("ListTwo").await;
    idle(b, 3).await;
    let uc = uuid_string(c.uuid());
    let t = expect_key(b, &a, "list uuids", "commands.list.players").await;
    let args = args_of(&t);
    assert_eq!(
        (int_arg(&args[0]), int_arg(&args[1])),
        (Some(2), Some(20)),
        "count, max"
    );
    let parts: Vec<Nbt> = match args[2].get("extra") {
        Some(Nbt::List(v)) => v.iter().map(|x| unwrap(x).clone()).collect(),
        _ => panic!(
            "two-player list must be a parent with siblings: {:?}",
            args[2]
        ),
    };
    assert_eq!(parts.len(), 3, "{parts:?}");
    assert_eq!(
        flat(&parts[0]),
        format!("commands.list.nameAndId[ListOne,{ua}]")
    );
    assert_eq!(flat(&parts[1]), ", ");
    assert_eq!(
        str_field(&parts[1], "color"),
        Some("gray"),
        "separator colour"
    );
    assert_eq!(
        flat(&parts[2]),
        format!("commands.list.nameAndId[ListTwo,{uc}]")
    );
    a.assert_healthy();
    c.assert_healthy();
}

dual! {
    setworldspawn_wraps_yaw_clamps_pitch_and_broadcasts_changes_only => setworldspawn_rotation();
    spawnpoint_single_multiple_angles_and_bounds => spawnpoint_feedback();
    defaultgamemode_always_succeeds_without_forcing_players => defaultgamemode_no_force();
    difficulty_query_same_value_failure_and_broadcast => difficulty_query_same_and_broadcast();
    gamemode_feedback_routing_and_send_command_feedback => gamemode_feedback_matrix();
    seed_reply_is_copyable_component => seed_copy_component();
    forceload_lifecycle_limits_and_feedback => forceload_lifecycle();
    kill_notfound_single_multiple_and_self => kill_variants();
    list_uuids_nonop_formats_name_and_uuid => list_uuids_nonop();
}
