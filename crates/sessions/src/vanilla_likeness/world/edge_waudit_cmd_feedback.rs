//! Player-feedback command keys not asserted elsewhere: bossbar unchanged
//! and visibility keys, clear test/multiple, particle, playsound, stopsound,
//! recipe multiple/take, title multiple, dialog, posteffect, fetchprofile
//! (Awaiting validation).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::*;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// VANILLA: `server/commands/BossBarCommands.java`: a new bar
///   (`CustomBossEvent` constructor) is WHITE, PROGRESS, value 0, max 100,
///   visible, without players. Setting an unchanged property throws
///   `set.color.unchanged`, `set.style.unchanged`, `set.value.unchanged`,
///   `set.max.unchanged`, `set.name.unchanged` (resolved name equal),
///   `set.players.unchanged` (`setPlayers` false), `set.visibility.unchanged.
///   visible|hidden`; changes reply `set.name.success` [display name],
///   `set.players.success.none` [display name] when the bar ends with no
///   players, `set.visible.success.hidden|visible` [display name];
///   `get visible` on a visible bar → `get.visible.visible` [display name].
///   `getDisplayName` = `chat.square_brackets` around the name.
/// EXPECT: the rows below in order.
/// DETECTS: unchanged updates reported as success, missing get/set keys.
async fn bossbar_keys(b: &Backend) {
    let a = b.join("BarOp").await;
    op(b, &a).await;
    ok_key(
        b,
        &a,
        "bossbar add edge:b \"B\"",
        "commands.bossbar.create.success",
    )
    .await;
    for (cmd, key) in [
        (
            "bossbar set edge:b color white",
            "commands.bossbar.set.color.unchanged",
        ),
        (
            "bossbar set edge:b style progress",
            "commands.bossbar.set.style.unchanged",
        ),
        (
            "bossbar set edge:b value 0",
            "commands.bossbar.set.value.unchanged",
        ),
        (
            "bossbar set edge:b max 100",
            "commands.bossbar.set.max.unchanged",
        ),
        (
            "bossbar set edge:b name \"B\"",
            "commands.bossbar.set.name.unchanged",
        ),
        (
            "bossbar set edge:b players",
            "commands.bossbar.set.players.unchanged",
        ),
        (
            "bossbar set edge:b visible true",
            "commands.bossbar.set.visibility.unchanged.visible",
        ),
    ] {
        err(b, &a, cmd, key, &[]).await;
    }
    ok(
        b,
        &a,
        "bossbar set edge:b name \"C\"",
        "commands.bossbar.set.name.success",
        &["chat.square_brackets[C]"],
    )
    .await;
    ok(
        b,
        &a,
        "bossbar get edge:b visible",
        "commands.bossbar.get.visible.visible",
        &["chat.square_brackets[C]"],
    )
    .await;
    ok_key(
        b,
        &a,
        "bossbar set edge:b players @s",
        "commands.bossbar.set.players.success.some",
    )
    .await;
    ok(
        b,
        &a,
        "bossbar set edge:b players",
        "commands.bossbar.set.players.success.none",
        &["chat.square_brackets[C]"],
    )
    .await;
    ok(
        b,
        &a,
        "bossbar set edge:b visible false",
        "commands.bossbar.set.visible.success.hidden",
        &["chat.square_brackets[C]"],
    )
    .await;
    err(
        b,
        &a,
        "bossbar set edge:b visible false",
        "commands.bossbar.set.visibility.unchanged.hidden",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "bossbar set edge:b visible true",
        "commands.bossbar.set.visible.success.visible",
        &["chat.square_brackets[C]"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/ClearInventoryCommands.java`: `maxCount == 0`
///   counts only (`RESPONSE_TEST`); results through `CommandResponseTracker`
///   (non-zero players): `clear.test.single` [total, player],
///   `clear.test.multiple` [total, players], `clear.success.multiple`
///   [total, players].
/// EXPECT: both players hold 5 stone: test @s → [5, ClrOp]; test @a →
///   [10, 2]; clear @a → [10, 2].
/// DETECTS: counting mode removing items, per-player messages.
async fn clear_keys(b: &Backend) {
    let a = b.join("ClrOp").await;
    let _p = b.join("ClrPeer").await;
    op(b, &a).await;
    ok_key(
        b,
        &a,
        "give @a minecraft:stone 5",
        "commands.give.success.multiple",
    )
    .await;
    ok(
        b,
        &a,
        "clear @s minecraft:stone 0",
        "commands.clear.test.single",
        &["5", "ClrOp"],
    )
    .await;
    ok(
        b,
        &a,
        "clear @a minecraft:stone 0",
        "commands.clear.test.multiple",
        &["10", "2"],
    )
    .await;
    ok(
        b,
        &a,
        "clear @a minecraft:stone",
        "commands.clear.success.multiple",
        &["10", "2"],
    )
    .await;
    a.assert_healthy();
}

fn particles(ev: &[Event]) -> Vec<(String, bool, bool, [f64; 3], i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Particles {
                particle,
                long_distance,
                always,
                pos,
                count,
                ..
            } => Some((
                particle.name().to_string(),
                *long_distance,
                *always,
                *pos,
                *count,
            )),
            _ => None,
        })
        .collect()
}

/// VANILLA: `server/commands/ParticleCommand.java` `sendParticles` →
///   `ServerLevel.sendParticles(player, …)`: sent only when the player's
///   block position is within 32 blocks of the point (512 with `force`);
///   none sent → `particle.failed`; else `particle.success` [particle id].
///   The packet carries `overrideLimiter` = force, `alwaysShow` false.
/// EXPECT: near normal → success + one packet (flame, false, false,
///   (0.5, 64, 0.5), 1); 100 blocks away normal → failed and no packet;
///   100 blocks away force → success + one packet with long distance true.
/// DETECTS: missing range gate, force ignored.
async fn particle_keys(b: &Backend) {
    let a = b.join("PartOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    let ev = ok_events(
        b,
        &a,
        "particle minecraft:flame 0.5 64 0.5 0 0 0 0 1 normal @s",
        "commands.particle.success",
        &["minecraft:flame"],
    )
    .await;
    assert_eq!(
        particles(&ev),
        vec![("flame".to_string(), false, false, [0.5, 64.0, 0.5], 1)]
    );
    let m = a.mark();
    err(
        b,
        &a,
        "particle minecraft:flame 0.5 64 100.5 0 0 0 0 1 normal @s",
        "commands.particle.failed",
        &[],
    )
    .await;
    assert!(
        particles(&a.events_since(m)).is_empty(),
        "no packet when out of range"
    );
    let ev = ok_events(
        b,
        &a,
        "particle minecraft:flame 0.5 64 100.5 0 0 0 0 1 force @s",
        "commands.particle.success",
        &["minecraft:flame"],
    )
    .await;
    assert_eq!(
        particles(&ev),
        vec![("flame".to_string(), true, false, [0.5, 64.0, 100.5], 1)]
    );
    a.assert_healthy();
}

fn sounds(ev: &[Event]) -> Vec<(Option<String>, i32, [i32; 3], f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                inline,
                source,
                pos,
                volume,
                pitch,
                ..
            } => Some((inline.clone(), *source, *pos, *volume, *pitch)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `server/commands/PlaySoundCommand.java` `playSound`: a
///   `Holder.direct(createVariableRangeEvent(id))` (inline sound, range 16
///   at volume 1); players farther than the range are skipped unless
///   `minVolume > 0`, which moves the sound 2 blocks from the player towards
///   the source with volume = minVolume; none → `playsound.failed`; one →
///   `success.single` [id, player]; several → `success.multiple` [id, count].
///   `ClientboundSoundPacket` positions are `(int)(coord * 8.0)`; MASTER is
///   ordinal 0 (`SoundSource`).
/// EXPECT: player at (0.5, 64, 0.5): near → single + (4, 512, 4) volume 1;
///   source at z 100.5 → failed; with minVolume 0.5 → single + (4, 512, 20)
///   volume 0.5; `@a` near → multiple [id, 2].
/// DETECTS: no range check, minVolume relocation missing, registered
///   instead of inline holder.
async fn playsound_keys(b: &Backend) {
    let a = b.join("SndOp").await;
    let _p = b.join("SndPeer").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    let id = "minecraft:entity.pig.ambient";
    let ev = ok_events(
        b,
        &a,
        &format!("playsound {id} master @s 0.5 64 0.5"),
        "commands.playsound.success.single",
        &[id, "SndOp"],
    )
    .await;
    assert_eq!(
        sounds(&ev),
        vec![(Some(id.to_string()), 0, [4, 512, 4], 1.0, 1.0)]
    );
    let m = a.mark();
    err(
        b,
        &a,
        &format!("playsound {id} master @s 0.5 64 100.5"),
        "commands.playsound.failed",
        &[],
    )
    .await;
    assert!(
        sounds(&a.events_since(m)).is_empty(),
        "no sound out of range"
    );
    let ev = ok_events(
        b,
        &a,
        &format!("playsound {id} master @s 0.5 64 100.5 1 1 0.5"),
        "commands.playsound.success.single",
        &[id, "SndOp"],
    )
    .await;
    assert_eq!(
        sounds(&ev),
        vec![(Some(id.to_string()), 0, [4, 512, 20], 0.5, 1.0)]
    );
    ok(
        b,
        &a,
        &format!("playsound {id} master @a 0.5 64 0.5"),
        "commands.playsound.success.multiple",
        &[id, "2"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/StopSoundCommand.java`: every target gets
///   `ClientboundStopSoundPacket(sound, source)` (flags 1 = source, 2 =
///   name; source = `SoundSource` ordinal, MASTER 0, HOSTILE 5); feedback
///   `sourceless.any`, `sourceless.sound` [id] (`*` form), `source.any`
///   [source name], `source.sound` [id, source name].
/// EXPECT: four rows, each with exactly one matching StopSound packet.
/// DETECTS: missing stop-sound packet or wrong flag encoding.
async fn stopsound_keys(b: &Backend) {
    let a = b.join("StopSndOp").await;
    op(b, &a).await;
    let id = "minecraft:entity.pig.ambient";
    let rows: [(String, &str, Vec<&str>, (u8, Option<i32>, Option<String>)); 4] = [
        (
            "stopsound @s".to_string(),
            "commands.stopsound.success.sourceless.any",
            vec![],
            (0, None, None),
        ),
        (
            format!("stopsound @s * {id}"),
            "commands.stopsound.success.sourceless.sound",
            vec![id],
            (2, None, Some(id.to_string())),
        ),
        (
            "stopsound @s master".to_string(),
            "commands.stopsound.success.source.any",
            vec!["master"],
            (1, Some(0), None),
        ),
        (
            format!("stopsound @s hostile {id}"),
            "commands.stopsound.success.source.sound",
            vec![id, "hostile"],
            (3, Some(5), Some(id.to_string())),
        ),
    ];
    for (cmd, key, args, pkt) in rows {
        let ev = ok_events(b, &a, &cmd, key, &args).await;
        let got: Vec<_> = raws(&ev, cb::STOP_SOUND)
            .iter()
            .map(|r| stop_sound(r))
            .collect();
        assert_eq!(got, vec![pkt], "/{cmd}: StopSound packets");
    }
    a.assert_healthy();
}

/// VANILLA: `server/commands/RecipeCommand.java`: `give` / `take` count
///   changed recipes per player (`awardRecipes` / `resetRecipes`); several
///   players → `give.success.multiple` / `take.success.multiple` [total,
///   players]; nothing taken → `take.failed`.
/// EXPECT: after taking everything (setup), give stick to both → [2, 2],
///   take it → [2, 2], take again → failed.
/// DETECTS: per-player messages, failure on no-op take missing.
async fn recipe_keys(b: &Backend) {
    let a = b.join("RecOp").await;
    let _p = b.join("RecPeer").await;
    op(b, &a).await;
    setup(b, &a, "recipe take @a *").await;
    ok(
        b,
        &a,
        "recipe give @a minecraft:stick",
        "commands.recipe.give.success.multiple",
        &["2", "2"],
    )
    .await;
    ok(
        b,
        &a,
        "recipe take @a minecraft:stick",
        "commands.recipe.take.success.multiple",
        &["2", "2"],
    )
    .await;
    err(
        b,
        &a,
        "recipe take @a minecraft:stick",
        "commands.recipe.take.failed",
        &[],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TitleCommand.java`: two targets →
///   `show.title.multiple`, `times.multiple`, `cleared.multiple`,
///   `reset.multiple` [2].
/// EXPECT: the four multiple keys with argument 2.
/// DETECTS: single messages for several targets.
async fn title_keys(b: &Backend) {
    let a = b.join("TitOp").await;
    let _p = b.join("TitPeer").await;
    op(b, &a).await;
    for (cmd, key) in [
        ("title @a title \"x\"", "commands.title.show.title.multiple"),
        ("title @a times 1 2 3", "commands.title.times.multiple"),
        ("title @a clear", "commands.title.cleared.multiple"),
        ("title @a reset", "commands.title.reset.multiple"),
    ] {
        ok(b, &a, cmd, key, &["2"]).await;
    }
    a.assert_healthy();
}

/// VANILLA: `server/commands/DialogCommand.java`: `show` →
///   `ServerPlayer.openDialog` (`ClientboundShowDialogPacket`, a registry
///   holder: VarInt id + 1, never 0 for a registered dialog) and
///   `dialog.show.single|multiple`; `clear` → `ClientboundClearDialogPacket`
///   (empty) and `dialog.clear.single|multiple`.
/// EXPECT: rows below; one ShowDialog / ClearDialog per target.
/// DETECTS: missing dialog packets or keys.
async fn dialog_keys(b: &Backend) {
    let a = b.join("DlgOp").await;
    let p = b.join("DlgPeer").await;
    op(b, &a).await;
    let ev = ok_events(
        b,
        &a,
        "dialog show @s minecraft:server_links",
        "commands.dialog.show.single",
        &["DlgOp"],
    )
    .await;
    let s = raws(&ev, cb::SHOW_DIALOG);
    assert!(
        s.len() == 1 && s[0].first().is_some_and(|&x| x != 0),
        "one ShowDialog with a registry reference: {s:?}"
    );
    let pm = p.mark();
    ok(
        b,
        &a,
        "dialog show @a minecraft:server_links",
        "commands.dialog.show.multiple",
        &["2"],
    )
    .await;
    idle(b, 3).await;
    assert_eq!(
        raws(&p.events_since(pm), cb::SHOW_DIALOG).len(),
        1,
        "peer ShowDialog"
    );
    let ev = ok_events(
        b,
        &a,
        "dialog clear @s",
        "commands.dialog.clear.single",
        &["DlgOp"],
    )
    .await;
    assert_eq!(
        raws(&ev, cb::CLEAR_DIALOG),
        vec![Vec::<u8>::new()],
        "ClearDialog"
    );
    let pm = p.mark();
    ok(
        b,
        &a,
        "dialog clear @a",
        "commands.dialog.clear.multiple",
        &["2"],
    )
    .await;
    idle(b, 3).await;
    assert_eq!(
        raws(&p.events_since(pm), cb::CLEAR_DIALOG).len(),
        1,
        "peer ClearDialog"
    );
    a.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: `server/commands/PostEffectCommand.java` with
///   `ServerPlayer.addPostEffect` (false if present), `clearPostEffects`
///   (false if empty), `removePostEffect` (false if absent): zero changes →
///   `add.failed` / `clear.failed` / `remove.failed`; one →
///   `*.success.single`; several → `*.success.multiple`; `list` →
///   `list.empty` [player] or `list.success` [player, count, ids joined by
///   ", " in insertion order]. A change marks `postEffectsDirty`; the next
///   player tick sends `ClientboundPostEffectsPacket` with the full list.
/// EXPECT: rows below; after `add @a edge:fx` a PostEffects [edge:fx].
/// DETECTS: duplicate effects, missing packet, single/multiple confusion.
async fn posteffect_keys(b: &Backend) {
    let a = b.join("PfxOp").await;
    let _p = b.join("PfxPeer").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "posteffect list @s",
        "commands.posteffect.list.empty",
        &["PfxOp"],
    )
    .await;
    err(
        b,
        &a,
        "posteffect clear @s",
        "commands.posteffect.clear.failed",
        &[],
    )
    .await;
    err(
        b,
        &a,
        "posteffect remove @s edge:fx",
        "commands.posteffect.remove.failed",
        &[],
    )
    .await;
    let m = a.mark();
    ok(
        b,
        &a,
        "posteffect add @a edge:fx",
        "commands.posteffect.add.success.multiple",
        &["edge:fx", "2"],
    )
    .await;
    let ev = wait_events(b, &a, m, 10, "PostEffects packet", |ev| {
        !raws(ev, cb::POST_EFFECTS).is_empty()
    })
    .await;
    let got: Vec<_> = raws(&ev, cb::POST_EFFECTS)
        .iter()
        .map(|r| post_effects(r))
        .collect();
    assert_eq!(
        got,
        vec![vec!["edge:fx".to_string()]],
        "PostEffects after add"
    );
    err(
        b,
        &a,
        "posteffect add @s edge:fx",
        "commands.posteffect.add.failed",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "posteffect add @s edge:fy",
        "commands.posteffect.add.success.single",
        &["edge:fy", "PfxOp"],
    )
    .await;
    ok(
        b,
        &a,
        "posteffect list @s",
        "commands.posteffect.list.success",
        &["PfxOp", "2", "edge:fx, edge:fy"],
    )
    .await;
    ok(
        b,
        &a,
        "posteffect remove @a edge:fx",
        "commands.posteffect.remove.success.multiple",
        &["edge:fx", "2"],
    )
    .await;
    ok(
        b,
        &a,
        "posteffect remove @s edge:fy",
        "commands.posteffect.remove.success.single",
        &["edge:fy", "PfxOp"],
    )
    .await;
    ok_key(
        b,
        &a,
        "posteffect add @a edge:fx",
        "commands.posteffect.add.success.multiple",
    )
    .await;
    ok(
        b,
        &a,
        "posteffect clear @s",
        "commands.posteffect.clear.success.single",
        &["PfxOp"],
    )
    .await;
    ok_key(
        b,
        &a,
        "posteffect add @s edge:fx",
        "commands.posteffect.add.success.single",
    )
    .await;
    ok(
        b,
        &a,
        "posteffect clear @a",
        "commands.posteffect.clear.success.multiple",
        &["2"],
    )
    .await;
    a.assert_healthy();
}

fn find_click(n: &Nbt, prefix: &str) -> bool {
    match n {
        Nbt::Compound(kv) => kv.iter().any(|(k, v)| {
            (k == "click_event"
                && v.get("command")
                    .and_then(Nbt::as_str)
                    .is_some_and(|c| c.starts_with(prefix)))
                || find_click(v, prefix)
        }),
        Nbt::List(v) => v.iter().any(|x| find_click(x, prefix)),
        _ => false,
    }
}

/// VANILLA: `server/commands/FetchProfileCommand.java` `printForEntity`:
///   a non-`Avatar` entity → `fetchprofile.no_profile` [display name]; a
///   player → `entity.success` [display name, `ComponentUtils.formatList`
///   (separator " ") of four green bracketed actions in order
///   `copy_component`, `give_item` (run_command `give @s
///   minecraft:player_head[profile=…]`), `summon_mannequin` (run_command
///   `summon minecraft:mannequin ~ ~ ~ {profile:…}`), `copy_text`].
///   `name` / `id` lookups go through `services().profileResolver()`
///   (network, ENV) and are not asserted.
/// EXPECT: marker → no_profile; self → entity.success with the four action
///   keys in order and both run_command prefixes.
/// DETECTS: missing profile actions or wrong click commands.
async fn fetchprofile_entity_keys(b: &Backend) {
    let a = b.join("ProfOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    ok_key(
        b,
        &a,
        "summon minecraft:marker 2 64 2 {Tags:[\"wm\"]}",
        "commands.summon.success",
    )
    .await;
    err(
        b,
        &a,
        "fetchprofile entity @e[tag=wm,limit=1]",
        "commands.fetchprofile.no_profile",
        &["entity.minecraft.marker"],
    )
    .await;
    let t = ok_key(
        b,
        &a,
        "fetchprofile entity @s",
        "commands.fetchprofile.entity.success",
    )
    .await;
    let args = args_of(&t);
    assert_eq!(args.len(), 2, "{:?}", t.0);
    assert_eq!(flat(&args[0]), "ProfOp");
    let f = flat(&args[1]);
    let keys = [
        "chat.square_brackets[commands.fetchprofile.copy_component]",
        " chat.square_brackets[commands.fetchprofile.give_item]",
        " chat.square_brackets[commands.fetchprofile.summon_mannequin]",
        " chat.square_brackets[commands.fetchprofile.copy_text",
    ];
    let mut at = 0;
    for k in keys {
        let i = f[at..]
            .find(k)
            .unwrap_or_else(|| panic!("`{k}` in order in {f:?}"));
        at += i + k.len();
    }
    assert!(
        find_click(&args[1], "give @s minecraft:player_head[profile="),
        "give click"
    );
    assert!(
        find_click(&args[1], "summon minecraft:mannequin ~ ~ ~ {profile:"),
        "summon click"
    );
    a.assert_healthy();
}

dual! {
    bossbar_unchanged_visibility_and_players_none => bossbar_keys();
    clear_test_and_multiple_keys => clear_keys();
    particle_range_gate_and_force => particle_keys();
    playsound_single_multiple_failed_and_min_volume => playsound_keys();
    stopsound_four_keys_and_packets => stopsound_keys();
    recipe_give_take_multiple_and_take_failed => recipe_keys();
    title_multiple_keys => title_keys();
    dialog_show_clear_keys_and_packets => dialog_keys();
    posteffect_all_keys_and_packet => posteffect_keys();
    fetchprofile_entity_and_no_profile => fetchprofile_entity_keys();
}
