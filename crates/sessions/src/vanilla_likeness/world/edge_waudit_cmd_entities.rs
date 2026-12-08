//! Entity-targeting command keys not asserted elsewhere: attribute, effect,
//! enchant, ride, rotate, spectate, summon, swing, tag, teleport and
//! spreadplayers (Awaiting validation).
//!
//! Display names flatten through `edge_cmds_support::flat`: a player's name
//! is its literal name, an unnamed entity's name is its type description key
//! (`EntityType.getDescription`, e.g. `entity.minecraft.marker`).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// A marker (`EntityTypes.MARKER`: not living, `clientTrackingRange(0)`,
/// `Marker.couldAcceptPassenger` false) tagged `wm`.
async fn marker(b: &Backend, c: &crate::vanilla_likeness::harness::Client) {
    ok_key(
        b,
        c,
        "summon minecraft:marker 2 64 2 {Tags:[\"wm\"]}",
        "commands.summon.success",
    )
    .await;
}

/// VANILLA: `server/commands/AttributeCommand.java`:
///   `getLivingEntity` → `failed.entity` [target display name] for a
///   non-living target; `getEntityWithAttribute` → `failed.no_attribute`
///   [target, attribute description] (`Player.createAttributes` has no
///   `flying_speed`); `get` → `value.get.success` [description, target,
///   double value]; `base reset` → `AttributeMap.resetBaseValue` to the
///   supplier default (`Player.createAttributes` movement_speed
///   0.10000000149011612) and `base_value.reset.success` [description,
///   target, value]; a second `modifier add` with the same id →
///   `failed.modifier_already_present` [id, description, target] (the
///   exception lambda reorders its `(target, attribute, modifier)`
///   parameters); `modifier value get` → `modifier.value.get.success` [id,
///   description, target, value]; an absent id → `failed.no_modifier`
///   [description, target, id]. Identifiers pass through
///   `translatableEscape` as strings. Descriptions are
///   `attribute.name.<path>` (`Attributes.java`).
/// EXPECT: the rows below in order.
/// DETECTS: missing keys, swapped argument orders, base reset to 0 or to the
///   attribute's global default 0.7 instead of the player supplier value.
async fn attribute_keys(b: &Backend) {
    let a = b.join("AttrOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    marker(b, &a).await;
    err(
        b,
        &a,
        "attribute @e[tag=wm,limit=1] minecraft:max_health get",
        "commands.attribute.failed.entity",
        &["entity.minecraft.marker"],
    )
    .await;
    err(
        b,
        &a,
        "attribute @s minecraft:flying_speed get",
        "commands.attribute.failed.no_attribute",
        &["AttrOp", "attribute.name.flying_speed"],
    )
    .await;
    ok(
        b,
        &a,
        "attribute @s minecraft:max_health get",
        "commands.attribute.value.get.success",
        &["attribute.name.max_health", "AttrOp", "20.0"],
    )
    .await;
    ok_key(
        b,
        &a,
        "attribute @s minecraft:movement_speed base set 0.2",
        "commands.attribute.base_value.set.success",
    )
    .await;
    ok(
        b,
        &a,
        "attribute @s minecraft:movement_speed base reset",
        "commands.attribute.base_value.reset.success",
        &[
            "attribute.name.movement_speed",
            "AttrOp",
            "0.10000000149011612",
        ],
    )
    .await;
    ok_key(
        b,
        &a,
        "attribute @s minecraft:luck modifier add edge:m 1.5 add_value",
        "commands.attribute.modifier.add.success",
    )
    .await;
    err(
        b,
        &a,
        "attribute @s minecraft:luck modifier add edge:m 2 add_value",
        "commands.attribute.failed.modifier_already_present",
        &["edge:m", "attribute.name.luck", "AttrOp"],
    )
    .await;
    ok(
        b,
        &a,
        "attribute @s minecraft:luck modifier value get edge:m",
        "commands.attribute.modifier.value.get.success",
        &["edge:m", "attribute.name.luck", "AttrOp", "1.5"],
    )
    .await;
    err(
        b,
        &a,
        "attribute @s minecraft:luck modifier value get edge:none",
        "commands.attribute.failed.no_modifier",
        &["attribute.name.luck", "AttrOp", "edge:none"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/EffectCommands.java`: `clear` with nothing to
///   remove → `clear.everything.failed`; `clear <effect>` with nothing →
///   `clear.specific.failed`; `give @a speed 30 0` to two players →
///   `give.success.multiple` [effect name, 2, 30] (`duration / 20`); a
///   shorter same-amplifier give is rejected by every target
///   (`MobEffectInstance.update` keeps the longer one, `addEffect` false) →
///   `give.failed`; `clear @a speed` → `clear.specific.success.multiple`
///   [effect name, 2]; `clear @a` → `clear.everything.success.multiple` [2];
///   `clear @s` with one effect → `clear.everything.success.single` [name].
///   Effect names are `effect.minecraft.<id>` (`MobEffect.getDisplayName`).
/// EXPECT: the rows below in order.
/// DETECTS: per-target message spam, multiple/single confusion, a shorter
///   effect overriding a longer one.
async fn effect_keys(b: &Backend) {
    let a = b.join("FxOp").await;
    let _p = b.join("FxPeer").await;
    op(b, &a).await;
    err(
        b,
        &a,
        "effect clear @s",
        "commands.effect.clear.everything.failed",
        &[],
    )
    .await;
    err(
        b,
        &a,
        "effect clear @s minecraft:speed",
        "commands.effect.clear.specific.failed",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "effect give @a minecraft:speed 30 0",
        "commands.effect.give.success.multiple",
        &["effect.minecraft.speed", "2", "30"],
    )
    .await;
    err(
        b,
        &a,
        "effect give @a minecraft:speed 10 0",
        "commands.effect.give.failed",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "effect clear @a minecraft:speed",
        "commands.effect.clear.specific.success.multiple",
        &["effect.minecraft.speed", "2"],
    )
    .await;
    ok_key(
        b,
        &a,
        "effect give @a minecraft:haste 30 0",
        "commands.effect.give.success.multiple",
    )
    .await;
    ok(
        b,
        &a,
        "effect clear @a",
        "commands.effect.clear.everything.success.multiple",
        &["2"],
    )
    .await;
    ok_key(
        b,
        &a,
        "effect give @s minecraft:haste 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    ok(
        b,
        &a,
        "effect clear @s",
        "commands.effect.clear.everything.success.single",
        &["FxOp"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/EnchantCommand.java` `enchant`: a single
///   non-living target → `failed.entity` [`getDisplayName().getString()`,
///   resolved through the server language `en_us`: "Marker"]; two players
///   holding swords → `success.multiple` [`Enchantment.getFullname`, 2],
///   where the full name is the description `enchantment.minecraft.sharpness`
///   + " " + `enchantment.level.1` (max level 5 != 1).
/// EXPECT: the two rows.
/// DETECTS: untranslated / component name in failed.entity, single message
///   for several targets, missing level suffix.
async fn enchant_keys(b: &Backend) {
    let a = b.join("EnchOp").await;
    let _p = b.join("EnchPeer").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    marker(b, &a).await;
    err(
        b,
        &a,
        "enchant @e[tag=wm,limit=1] minecraft:sharpness 1",
        "commands.enchant.failed.entity",
        &["Marker"],
    )
    .await;
    ok_key(
        b,
        &a,
        "give @a minecraft:diamond_sword",
        "commands.give.success.multiple",
    )
    .await;
    ok(
        b,
        &a,
        "enchant @a minecraft:sharpness 1",
        "commands.enchant.success.multiple",
        &["enchantment.minecraft.sharpness enchantment.level.1", "2"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/RideCommand.java`: `dismount` without a
///   vehicle → `not_riding` [target]; vehicle = player → `cant_ride_players`
///   (checked before the loop and dimension checks, so `ride @s mount @s`
///   hits it); a vehicle among the target's passengers → `failure.loop`;
///   a vehicle in another level → `failure.wrong_dimension`;
///   `Entity.startRiding` refusing (`Marker.couldAcceptPassenger` false) →
///   `failure.generic` [target, vehicle]; mounting while riding →
///   `already_riding` [target, current vehicle]; `dismount` →
///   `dismount.success` [target, vehicle]. `EntitySelector` with no position
///   constraint searches every level, so `@e[tag=rn]` finds the Nether pig.
/// EXPECT: the rows below in order.
/// DETECTS: missing ride failure branches or wrong check order.
async fn ride_keys(b: &Backend) {
    let a = b.join("RideOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    marker(b, &a).await;
    for (tag, x) in [("r1", 4), ("r2", 6), ("r3", 8)] {
        ok_key(
            b,
            &a,
            &format!("summon minecraft:pig {x} 64 4 {{Tags:[\"{tag}\"],NoAI:1b}}"),
            "commands.summon.success",
        )
        .await;
    }
    err(
        b,
        &a,
        "ride @s dismount",
        "commands.ride.not_riding",
        &["RideOp"],
    )
    .await;
    err(
        b,
        &a,
        "ride @s mount @s",
        "commands.ride.mount.failure.cant_ride_players",
        &[],
    )
    .await;
    err(
        b,
        &a,
        "ride @s mount @e[tag=wm,limit=1]",
        "commands.ride.mount.failure.generic",
        &["RideOp", "entity.minecraft.marker"],
    )
    .await;
    ok_key(
        b,
        &a,
        "ride @e[tag=r2,limit=1] mount @e[tag=r1,limit=1]",
        "commands.ride.mount.success",
    )
    .await;
    err(
        b,
        &a,
        "ride @e[tag=r1,limit=1] mount @e[tag=r2,limit=1]",
        "commands.ride.mount.failure.loop",
        &[],
    )
    .await;
    ok_key(
        b,
        &a,
        "execute in minecraft:the_nether run forceload add 0 0",
        "commands.forceload.added.single",
    )
    .await;
    ok_key(
        b,
        &a,
        "execute in minecraft:the_nether run summon minecraft:pig 0.5 64 0.5 {Tags:[\"rn\"],NoAI:1b,NoGravity:1b}",
        "commands.summon.success",
    )
    .await;
    err(
        b,
        &a,
        "ride @s mount @e[tag=rn,limit=1]",
        "commands.ride.mount.failure.wrong_dimension",
        &[],
    )
    .await;
    ok_key(
        b,
        &a,
        "ride @s mount @e[tag=r3,limit=1]",
        "commands.ride.mount.success",
    )
    .await;
    err(
        b,
        &a,
        "ride @s mount @e[tag=r1,limit=1]",
        "commands.ride.already_riding",
        &["RideOp", "entity.minecraft.pig"],
    )
    .await;
    ok(
        b,
        &a,
        "ride @s dismount",
        "commands.ride.dismount.success",
        &["RideOp", "entity.minecraft.pig"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/RotateCommand.java` `rotate` (both the
///   rotation and the `facing` forms) → `commands.rotate.success` [target].
/// EXPECT: both forms reply with the target's name.
/// DETECTS: missing feedback.
async fn rotate_keys(b: &Backend) {
    let a = b.join("RotOp").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "rotate @s 90 10",
        "commands.rotate.success",
        &["RotOp"],
    )
    .await;
    ok(
        b,
        &a,
        "rotate @s facing 5 64 5",
        "commands.rotate.success",
        &["RotOp"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/SpectateCommand.java` `spectate`: target ==
///   player → `spectate.self`; player not a spectator → `not_spectator`
///   [player]; a target whose type has `clientTrackingRange() == 0`
///   (marker) → `cannot_spectate` [target]; else `ServerPlayer.setCamera`
///   (sends `ClientboundSetCameraPacket(camera)` when the camera changes)
///   and `success.started` [target] / `success.stopped` (null target →
///   camera = the player itself).
/// EXPECT: rows below; SetCamera with the peer's entity id after `started`,
///   with the spectator's own id after `stopped`.
/// DETECTS: spectating outside spectator mode, spectating untracked
///   entities, missing or wrong SetCamera ids.
async fn spectate_keys(b: &Backend) {
    let a = b.join("SpecOp").await;
    let p = b.join("SpecPeer").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    marker(b, &a).await;
    err(
        b,
        &a,
        "spectate",
        "commands.spectate.not_spectator",
        &["SpecOp"],
    )
    .await;
    ok_key(
        b,
        &a,
        "gamemode spectator",
        "commands.gamemode.success.self",
    )
    .await;
    err(b, &a, "spectate @s", "commands.spectate.self", &[]).await;
    err(
        b,
        &a,
        "spectate @e[tag=wm,limit=1]",
        "commands.spectate.cannot_spectate",
        &["entity.minecraft.marker"],
    )
    .await;
    let ev = ok_events(
        b,
        &a,
        "spectate SpecPeer",
        "commands.spectate.success.started",
        &["SpecPeer"],
    )
    .await;
    let cams: Vec<i32> = raws(&ev, cb::SET_CAMERA)
        .iter()
        .map(|r| camera(r))
        .collect();
    assert_eq!(
        cams,
        vec![eid(&p)],
        "SetCamera after started = peer entity id"
    );
    let ev = ok_events(b, &a, "spectate", "commands.spectate.success.stopped", &[]).await;
    let cams: Vec<i32> = raws(&ev, cb::SET_CAMERA)
        .iter()
        .map(|r| camera(r))
        .collect();
    assert_eq!(
        cams,
        vec![eid(&a)],
        "SetCamera after stopped = own entity id"
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/SummonCommand.java` `createEntity`:
///   `Level.isInSpawnableBounds` false (|x| >= 30000000) →
///   `summon.invalidPosition`; `tryAddFreshEntityWithPassengers` false for
///   an already used UUID → `summon.failed.uuid`.
/// EXPECT: invalidPosition, first UUID summon succeeds, the second fails.
/// DETECTS: spawning outside the world or duplicate UUIDs.
async fn summon_keys(b: &Backend) {
    let a = b.join("SumOp").await;
    op(b, &a).await;
    err(
        b,
        &a,
        "summon minecraft:pig 30000000 64 0",
        "commands.summon.invalidPosition",
        &[],
    )
    .await;
    let cmd = "summon minecraft:pig 3 64 3 {UUID:[I;1,2,3,4],NoAI:1b}";
    ok_key(b, &a, cmd, "commands.summon.success").await;
    err(b, &a, cmd, "commands.summon.failed.uuid", &[]).await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/SwingCommand.java`: only `LivingEntity`
///   targets are tracked; none → `swing.failed.notliving`
///   (`CommandResponseTracker.Messages` onZero); one → `success.single`
///   [name]; several → `success.multiple` [count].
/// EXPECT: marker → notliving; no-argument form → single [self]; `@a` with
///   two players → multiple [2].
/// DETECTS: swinging non-living entities, wrong single/multiple choice.
async fn swing_keys(b: &Backend) {
    let a = b.join("SwingOp").await;
    let _p = b.join("SwingPeer").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    marker(b, &a).await;
    err(
        b,
        &a,
        "swing @e[tag=wm]",
        "commands.swing.failed.notliving",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "swing",
        "commands.swing.success.single",
        &["SwingOp"],
    )
    .await;
    ok(b, &a, "swing @a", "commands.swing.success.multiple", &["2"]).await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TagCommand.java` `listTags`: each entity is
///   tracked with its tag count and the no-tag message uses
///   `CommandResponseTracker.sendFeedback` with the default `NON_ZERO`
///   element type, so with zero tags the single-element slot is empty and
///   `list.multiple.empty` [0] is sent even for ONE target (TRAP); with tags
///   on two players → `list.multiple.success` [2, distinct tag count,
///   `ComponentUtils.formatList(Collection<String>)` = sorted, ", "-joined];
///   `remove` from both → `remove.success.multiple` [name, 2]; nothing
///   removed → `remove.failed`.
/// EXPECT: the rows below in order.
/// DETECTS: single.empty for one untagged target (an existing
///   `commands_matrix` expectation, see the area doc), unsorted lists,
///   missing failure.
async fn tag_keys(b: &Backend) {
    let a = b.join("TagOp").await;
    let _p = b.join("TagPeer").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "tag @a list",
        "commands.tag.list.multiple.empty",
        &["0"],
    )
    .await;
    ok(
        b,
        &a,
        "tag @s list",
        "commands.tag.list.multiple.empty",
        &["0"],
    )
    .await;
    ok_key(b, &a, "tag @a add b2", "commands.tag.add.success.multiple").await;
    ok_key(b, &a, "tag @a add a1", "commands.tag.add.success.multiple").await;
    ok(
        b,
        &a,
        "tag @a list",
        "commands.tag.list.multiple.success",
        &["2", "2", "a1, b2"],
    )
    .await;
    ok(
        b,
        &a,
        "tag @a remove a1",
        "commands.tag.remove.success.multiple",
        &["a1", "2"],
    )
    .await;
    err(b, &a, "tag @s remove a1", "commands.tag.remove.failed", &[]).await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TeleportCommand.java` responses:
///   `success.entity.single` [entity, destination], `success.entity.multiple`
///   [count, destination], `success.location.multiple` [count, x, y, z] with
///   `formatDouble` = `String.format("%f")`; `Vec3Argument` centres integer
///   x / z (`WorldCoordinate.parseDouble`: +0.5 without a dot).
/// EXPECT: `tp @s TpPeer` → single [TpOp, TpPeer]; `tp @a @s` → multiple
///   [2, TpOp]; `tp @a 1 64 1` → location.multiple [2, 1.500000, 64.000000,
///   1.500000].
/// DETECTS: missing teleport feedback variants, uncentred coordinates,
///   different number formatting.
async fn teleport_keys(b: &Backend) {
    let a = b.join("TpOp").await;
    let _p = b.join("TpPeer").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "tp @s TpPeer",
        "commands.teleport.success.entity.single",
        &["TpOp", "TpPeer"],
    )
    .await;
    ok(
        b,
        &a,
        "tp @a @s",
        "commands.teleport.success.entity.multiple",
        &["2", "TpOp"],
    )
    .await;
    ok(
        b,
        &a,
        "tp @a 1 64 1",
        "commands.teleport.success.location.multiple",
        &["2", "1.500000", "64.000000", "1.500000"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/SpreadPlayersCommand.java`: `maxHeight <
///   level.getMinY()` → `failed.invalid.height` [maxHeight, minY = -64];
///   success → `success.entities` / `success.teams` [positions, center.x,
///   center.y (floats; `Vec2Argument.vec2()` centres "0" to 0.5), "%.2f" of
///   the average distance, which is 0.0 for fewer than two entities];
///   10000 iterations without a collision-free layout → `failed.entities` /
///   `failed.teams` [positions, center.x, center.y, "%.2f" min distance].
///   Positions = entities, or distinct teams when respecting teams (a
///   teamless player counts as the `null` team).
/// EXPECT: rows below. Two positions confined to a 2 x 2 square with spread
///   distance 100 always collide; their last min distance is random but at
///   most 2 * sqrt(2) = 2.83.
/// DETECTS: missing height check, uncentred center, wrong team counting.
async fn spreadplayers_keys(b: &Backend) {
    let a = b.join("SpreadOp").await;
    let _p = b.join("SpreadPeer").await;
    op(b, &a).await;
    err(
        b,
        &a,
        "spreadplayers 0 0 1 10 under -65 false @s",
        "commands.spreadplayers.failed.invalid.height",
        &["-65", "-64"],
    )
    .await;
    ok(
        b,
        &a,
        "spreadplayers 0 0 0 5 false @s",
        "commands.spreadplayers.success.entities",
        &["1", "0.5", "0.5", "0.00"],
    )
    .await;
    ok(
        b,
        &a,
        "spreadplayers 0 0 0 5 true @s",
        "commands.spreadplayers.success.teams",
        &["1", "0.5", "0.5", "0.00"],
    )
    .await;
    for (cmd, key) in [
        (
            "spreadplayers 0 0 100 1 false @a",
            "commands.spreadplayers.failed.entities",
        ),
        (
            "spreadplayers 0 0 100 1 true @a",
            "commands.spreadplayers.failed.teams",
        ),
    ] {
        if key.ends_with("teams") {
            ok_key(b, &a, "team add sp", "commands.team.add.success").await;
            ok_key(
                b,
                &a,
                "team join sp SpreadOp",
                "commands.team.join.success.single",
            )
            .await;
        }
        let t = exec_error(b, &a, cmd, key).await;
        let args = fargs(&t);
        assert_eq!(&args[..3], ["2", "0.5", "0.5"], "/{cmd}: {:?}", t.0);
        let d: f64 = args[3].parse().unwrap_or(f64::NAN);
        assert!(
            args[3].len() >= 4
                && args[3].as_bytes()[args[3].len() - 3] == b'.'
                && (0.0..=2.83).contains(&d),
            "/{cmd}: min distance must be a %.2f value in [0, 2.83], got {:?}",
            args[3]
        );
    }
    a.assert_healthy();
}

dual! {
    attribute_failure_and_get_keys => attribute_keys();
    effect_multiple_and_failure_keys => effect_keys();
    enchant_non_living_and_multiple_keys => enchant_keys();
    ride_every_failure_branch_and_dismount => ride_keys();
    rotate_success_both_forms => rotate_keys();
    spectate_keys_and_set_camera => spectate_keys();
    summon_invalid_position_and_duplicate_uuid => summon_keys();
    swing_not_living_single_multiple => swing_keys();
    tag_list_empty_is_multiple_and_remove_keys => tag_keys();
    teleport_entity_and_location_multiple_keys => teleport_keys();
    spreadplayers_height_success_and_failure_keys => spreadplayers_keys();
}
