//! `/summon` end to end: feedback text, parse and execution errors, the
//! spawnable-bounds boundary pairs, the Peaceful refusal list, finalizeSpawn
//! with and without an NBT argument, and one mob of every `MobCategory`
//! (Awaiting validation).
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{fmt_events, last_difficulty};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `server/commands/SummonCommand.java` `spawnEntity`:
///   `sendSuccess(Component.translatable("commands.summon.success",
///   entity.getDisplayName()), true)`. `world/entity/Entity.java`
///   `getDisplayName` = `PlayerTeam.formatNameForTeam(team, getName())`
///   (no team: `name.copy()`) styled with `createHoverEvent()`
///   (`HoverEvent.ShowEntity(type, uuid, getName())`) and
///   `withInsertion(getStringUUID())`; `getName` is the custom name when
///   set, else `getTypeName()` = `EntityType.getDescription()`
///   (`entity.minecraft.<path>`). `network/chat/HoverEvent.java`:
///   `show_entity` with fields `id`, `uuid` (`UUIDUtil.LENIENT_CODEC`,
///   encoded as an int array), `name`.
/// EXPECT: plain cow → argument `{translate: entity.minecraft.cow}`;
///   `CustomName:"Bessie"` → literal `Bessie`; both carry
///   `insertion` = the AddEntity UUID string and a `show_entity` hover with
///   `id` minecraft:cow and the same UUID.
/// DETECTS: a missing or plain-string argument, the type name instead of the
///   custom name, a UUID that does not match the paired entity.
async fn summon_feedback_names_the_entity(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let plain = summon(b, &c, "cow", [2.5, 64.0, 4.5], "{NoAI:1b}").await;
    let named = summon(
        b,
        &c,
        "cow",
        [5.5, 64.0, 4.5],
        "{NoAI:1b,CustomName:\"Bessie\"}",
    )
    .await;
    for (s, want) in [(&plain, "entity.minecraft.cow"), (&named, "Bessie")] {
        let args = args_of(&s.feedback);
        assert_eq!(
            args.len(),
            1,
            "commands.summon.success has one argument (the display name); got {}",
            flat(&s.feedback.0)
        );
        let a = &args[0];
        assert_eq!(flat(a), want, "display name of entity #{}: {a:?}", s.id);
        assert_eq!(
            a.get("insertion").and_then(Nbt::as_str),
            Some(uuid_string(s.uuid).as_str()),
            "display name insertion = Entity.getStringUUID of the paired entity: {a:?}"
        );
        let hover = a.get("hover_event").cloned().unwrap_or(Nbt::End);
        assert_eq!(
            hover.get("action").and_then(Nbt::as_str),
            Some("show_entity"),
            "hover action: {a:?}"
        );
        assert_eq!(
            hover.get("id").and_then(Nbt::as_str),
            Some("minecraft:cow"),
            "hover entity type: {hover:?}"
        );
        assert_eq!(
            hover.get("uuid"),
            Some(&Nbt::IntArray(uuid_ints(s.uuid))),
            "hover uuid (UUIDUtil int array): {hover:?}"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `commands/arguments/ResourceArgument.java`: `parse` reads the
///   identifier and throws `ERROR_UNKNOWN_RESOURCE.createWithContext(reader,
///   id, registry)` (`argument.resource.not_found` [id, registry]) at the
///   cursor after the identifier → `Commands.finishParsing` sends the error
///   and a context line (ELLIPSIS + 10 characters before the cursor).
///   `getSummonableEntityType` (run inside `executes`) throws
///   `entity.not_summonable` [id] for types built with `.noSummon()`
///   (`world/entity/EntityTypes.java`: only PLAYER and FISHING_BOBBER) →
///   one red execution error.
/// EXPECT: `minecraft:not_a_mob` → parse error not_found
///   [minecraft:not_a_mob, minecraft:entity_type], context `...:not_a_mob`;
///   player and fishing_bobber → execution error not_summonable [id]; no
///   AddEntity for any of them.
/// DETECTS: unknown types reported as `summon.failed` or as an unknown
///   command, players or bobbers being summonable.
async fn summon_unknown_and_unsummonable_types(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let mark = c.mark();
    let (e, before) = parse_fail(
        b,
        &c,
        "summon minecraft:not_a_mob 2.5 64.0 4.5",
        "argument.resource.not_found",
    )
    .await;
    assert_eq!(
        args_of(&e).iter().map(flat).collect::<Vec<_>>(),
        vec!["minecraft:not_a_mob", "minecraft:entity_type"],
        "not_found arguments"
    );
    assert_eq!(
        before, "...:not_a_mob",
        "context: ELLIPSIS + the 10 characters before the cursor after the identifier"
    );
    for kind in ["player", "fishing_bobber"] {
        let t = exec_fail(
            b,
            &c,
            &format!("summon minecraft:{kind} 2.5 64.0 4.5"),
            "entity.not_summonable",
        )
        .await;
        assert_eq!(
            args_of(&t).iter().map(flat).collect::<Vec<_>>(),
            vec![format!("minecraft:{kind}")],
            "not_summonable argument"
        );
    }
    b.tick(2).await;
    let ev = c.events_since(mark);
    assert!(
        adds(&ev).is_empty(),
        "no entity may be created by a failed /summon:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `SummonCommand.createEntity`: `BlockPos.containing(pos)` then
///   `Level.isInSpawnableBounds` (`world/level/Level.java` 171-188):
///   `x >= -30000000 && z >= -30000000 && x < 30000000 && z < 30000000`
///   and not `y < -20000000 || y >= 20000000`; otherwise
///   `commands.summon.invalidPosition`. `BlockPos.containing` floors.
/// EXPECT: per row: -30000000.0 ok / -30000000.5 invalid (floor -30000001),
///   29999999.5 ok / 30000000.0 invalid, for x and for z; y -20000000.0 ok
///   / -20000000.5 invalid, 19999999.5 ok / 20000000.0 invalid.
/// DETECTS: symmetric `abs() >= limit` checks (rejecting -30000000 and
///   -20000000), unfloored comparisons, missing height bounds.
/// LIMITS: rows far from the player only check the reply (their chunks are
///   not tracked, so no AddEntity is expected).
async fn summon_spawnable_bounds_boundary_pairs(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    const OK: &str = "commands.summon.success";
    const BAD: &str = "commands.summon.invalidPosition";
    let rows: [([f64; 3], &str); 12] = [
        ([-30000000.0, 64.0, 0.5], OK),
        ([-30000000.5, 64.0, 0.5], BAD),
        ([29999999.5, 64.0, 0.5], OK),
        ([30000000.0, 64.0, 0.5], BAD),
        ([0.5, 64.0, -30000000.0], OK),
        ([0.5, 64.0, -30000000.5], BAD),
        ([0.5, 64.0, 29999999.5], OK),
        ([0.5, 64.0, 30000000.0], BAD),
        ([4.5, -20000000.0, 4.5], OK),
        ([4.5, -20000000.5, 4.5], BAD),
        ([6.5, 19999999.5, 6.5], OK),
        ([6.5, 20000000.0, 6.5], BAD),
    ];
    let mut wrong = Vec::new();
    for (pos, key) in rows {
        let cmd = summon_cmd("pig", pos, "{NoAI:1b,NoGravity:1b}");
        let (texts, _) = reply(b, &c, &cmd).await;
        let got = texts.first().and_then(key_of);
        let failed = texts.first().is_some_and(is_failure);
        if got.as_deref() != Some(key) || failed != (key == BAD) || texts.len() != 1 {
            wrong.push(format!("/{cmd}: vanilla `{key}`; got\n{}", show(&texts)));
        }
    }
    assert!(
        wrong.is_empty(),
        "spawnable bounds rows:\n{}",
        wrong.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `SummonCommand.createEntity`: on PEACEFUL,
///   `!type.isAllowedInPeaceful()` throws `commands.summon.failed.peaceful`
///   before the entity is created. `EntityType.allowedInPeaceful` is false
///   exactly for the 38 types built with `.notInPeaceful()`
///   (`world/entity/EntityTypes.java`); the MONSTER-category types
///   piglin, shulker, zombie_horse, camel_husk, sulfur_cube and
///   zombie_nautilus are allowed. `DifficultyCommand` replies
///   `commands.difficulty.success` and `MinecraftServer.setDifficulty`
///   sends ChangeDifficulty(0).
/// EXPECT: each of the 38 types fails with failed.peaceful (one red
///   execution error, no AddEntity); each allowed monster and a cow
///   succeed and pair.
/// DETECTS: refusing by category instead of by type (piglin, shulker,
///   zombie_horse...), accepting any not-in-peaceful type.
async fn summon_in_peaceful_refuses_exactly_not_in_peaceful_types(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    ok(b, &c, "difficulty peaceful", "commands.difficulty.success").await;
    wait_events(b, &c, 0, 5, "ChangeDifficulty(PEACEFUL)", |ev| {
        last_difficulty(ev) == Some(0)
    })
    .await;
    let mark = c.mark();
    let mut wrong = Vec::new();
    for kind in NOT_IN_PEACEFUL {
        let cmd = summon_cmd(kind, [4.5, 64.0, 6.5], "{NoAI:1b}");
        let (texts, _) = reply(b, &c, &cmd).await;
        if !(texts.len() == 1
            && is_failure(&texts[0])
            && key_of(&texts[0]).as_deref() == Some("commands.summon.failed.peaceful"))
        {
            wrong.push(format!(
                "/{cmd}: vanilla failed.peaceful; got\n{}",
                show(&texts)
            ));
        }
    }
    b.tick(2).await;
    let refused_adds: Vec<_> = adds(&c.events_since(mark))
        .into_iter()
        .map(|a| vanilla::entity_type_name(a.2))
        .collect();
    assert!(
        wrong.is_empty() && refused_adds.is_empty(),
        "not-in-peaceful rows:\n{}\nAddEntity of refused types: {refused_adds:?}",
        wrong.join("\n")
    );
    for (i, kind) in [
        "piglin",
        "shulker",
        "zombie_horse",
        "camel_husk",
        "sulfur_cube",
        "zombie_nautilus",
        "cow",
    ]
    .iter()
    .enumerate()
    {
        let pos = [2.5 + 4.0 * i as f64, 64.0, 10.5];
        summon(b, &c, kind, pos, "{NoAI:1b}").await;
    }
    c.assert_healthy();
}

/// VANILLA: `SummonCommand.register`: without the `nbt` argument
///   `spawnEntity(..., finalize = true)`, with it `finalize = false`;
///   `createEntity` calls `Mob.finalizeSpawn` only when `finalize`.
///   `populateDefaultEquipmentSlots` sets the main hand unconditionally for:
///   `AbstractSkeleton` (skeleton, stray, bogged: BOW), `WitherSkeleton`
///   (STONE_SWORD, no super call), `Pillager` (CROSSBOW), `Vindicator`
///   (IRON_AXE, no raid), `PiglinBrute` (GOLDEN_AXE), `Vex` (IRON_SWORD);
///   each `finalizeSpawn` calls it. `ServerEntity.sendPairingData` sends
///   SetEquipment with the non-empty slots.
/// EXPECT: summoned without NBT → main hand (slot 0) holds the listed item;
///   the same type summoned with `{}` → no equipment at all.
/// DETECTS: finalizeSpawn skipped without NBT, or run despite an NBT
///   argument.
/// LIMITS: other slots (random armour, enchantments) are not asserted.
async fn summon_finalizes_only_without_nbt(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows = [
        ("skeleton", "bow"),
        ("stray", "bow"),
        ("bogged", "bow"),
        ("wither_skeleton", "stone_sword"),
        ("pillager", "crossbow"),
        ("vindicator", "iron_axe"),
        ("piglin_brute", "golden_axe"),
        ("vex", "iron_sword"),
    ];
    let mut wrong = Vec::new();
    for (i, (kind, item)) in rows.iter().enumerate() {
        let x = -10.5 + 3.0 * i as f64;
        let bare = summon(b, &c, kind, [x, 64.0, 6.5], "").await;
        let with = summon(b, &c, kind, [x, 64.0, 12.5], "{}").await;
        b.quiet().await;
        let ev = c.events_since(0);
        let main = equipment(&ev, bare.id)
            .into_iter()
            .find(|(s, _)| *s == 0)
            .map(|(_, n)| n);
        if main.as_deref() != Some(*item) {
            wrong.push(format!(
                "{kind} without NBT: main hand {item} (finalizeSpawn); got {main:?}"
            ));
        }
        let eq = equipment(&ev, with.id);
        if !eq.is_empty() {
            wrong.push(format!("{kind} with {{}}: no equipment; got {eq:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "finalizeSpawn rows:\n{}",
        wrong.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `SummonCommand.createEntity` → `EntityType.loadEntityRecursive`
///   then `snapTo(pos, yRot, xRot)` with the loaded rotation (no `Rotation`
///   tag → 0, 0; `Entity.load` sets the head yaw to the yaw), then
///   `tryAddFreshEntityWithPassengers` → `ChunkMap.addEntity` →
///   `ServerEntity.sendPairingData` → `Entity.getAddEntityPacket` (data 0
///   for mobs and armor stands; velocity = delta movement, 0 for a NoAI
///   mob). Categories per `world/entity/EntityTypes.java`: zombie MONSTER,
///   cow CREATURE, bat AMBIENT, axolotl AXOLOTLS, glow_squid
///   UNDERGROUND_WATER_CREATURE, squid WATER_CREATURE, cod WATER_AMBIENT,
///   iron_golem and armor_stand MISC.
/// EXPECT: one summon per row: success argument `entity.minecraft.<type>`,
///   AddEntity of that type at exactly the requested position, velocity 0,
///   yaw / pitch / head yaw 0, data 0.
/// DETECTS: unsupported categories, rounded or gravity-shifted pairing
///   positions, random spawn yaw on /summon.
async fn summon_one_mob_of_every_category(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows = [
        ("zombie", "{NoAI:1b}"),
        ("cow", "{NoAI:1b}"),
        ("bat", "{NoAI:1b}"),
        ("axolotl", "{NoAI:1b}"),
        ("glow_squid", "{NoAI:1b}"),
        ("squid", "{NoAI:1b}"),
        ("cod", "{NoAI:1b}"),
        ("iron_golem", "{NoAI:1b}"),
        ("armor_stand", "{NoGravity:1b}"),
    ];
    let mut wrong = Vec::new();
    for (i, (kind, nbt)) in rows.iter().enumerate() {
        let pos = [-11.5 + 3.0 * i as f64, 64.0, 7.5];
        let s = summon(b, &c, kind, pos, nbt).await;
        let arg = args_of(&s.feedback).first().map(flat);
        if arg.as_deref() != Some(&format!("entity.minecraft.{kind}")) {
            wrong.push(format!(
                "{kind}: argument entity.minecraft.{kind}; got {arg:?}"
            ));
        }
        let add = s
            .events
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity {
                    id,
                    vel,
                    pitch,
                    yaw,
                    head_yaw,
                    data,
                    ..
                } if id == s.id => Some((vel, pitch, yaw, head_yaw, data)),
                _ => None,
            })
            .unwrap();
        if add != ([0.0; 3], 0, 0, 0, 0) {
            wrong.push(format!(
                "{kind}: AddEntity (vel, pitch, yaw, head_yaw, data) = ([0,0,0], 0, 0, 0, 0); got {add:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "category rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

dual! {
    summon_feedback_names_the_entity_with_hover_and_uuid_insertion => summon_feedback_names_the_entity();
    summon_unknown_type_parse_error_and_unsummonable_types_fail => summon_unknown_and_unsummonable_types();
    summon_spawnable_bounds_are_floored_and_asymmetric => summon_spawnable_bounds_boundary_pairs();
    summon_in_peaceful_refuses_exactly_the_38_not_in_peaceful_types => summon_in_peaceful_refuses_exactly_not_in_peaceful_types();
    summon_without_nbt_runs_finalize_spawn_and_with_nbt_does_not => summon_finalizes_only_without_nbt();
    summon_one_mob_of_every_category_pairs_at_the_requested_position => summon_one_mob_of_every_category();
}
