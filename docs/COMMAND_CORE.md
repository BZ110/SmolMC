# Command core: guide for command-family authors

SmolMC runs slash commands on a vanilla 26.3 command graph with a
brigadier-equivalent dispatcher. This guide covers adding or extending a
command handler. The code is in `crates/sessions/src/commands/`.

## How a command runs

1. A `ServerboundChatCommandPacket` reaches the connection's play loop.
   Console input reaches `Service::run_console`.
2. `commands::execute` parses the input with `dispatch::Parser { level }`.
   The parser walks the level-4 graph and skips nodes above the source's
   permission level, like brigadier's `parseNodes` with `canUse`.
3. A parse error produces the `Commands.finishParsing` output. That is the
   raw message, then the gray context line with the `...` ellipsis, the red
   underlined remainder and the red italic `command.context.here`. The line
   suggests `/` plus the input when clicked. A first word that names no
   usable command returns `Outcome::Unknown`. The caller then tries bridge
   commands before reporting `command.unknown.command`.
4. Otherwise the handler registered for the executed context's root literal
   runs. A redirect target counts as the root, so `tp` runs the `teleport`
   handler. The handler gets a `Ctx` and returns `Result<i32, CommandError>`.
   `Err(e)` is sent as one red failure line (`CommandSourceStack.handleError`).

The vanilla graph comes from `crates/sessions/data/commands/level0..4.bin`.
Each file is the exact `ClientboundCommandsPacket` payload that stock 26.3
sends a player at that level. `capture.rs` regenerates them with
`scripts/capture_command_trees.sh`. Joins and permission changes send those
bytes unchanged. A node's required level is the lowest level whose tree
contains its path.

## Adding a handler

Write a plain function in `commands/handlers.rs`, or in a new module for a
large family:

```rust
/// `server/commands/KillCommand.java` (as in `handlers::kill`).
pub fn kill(ctx: &mut Ctx<'_>) -> Result<i32, CommandError> {
    let targets = if ctx.arg("targets").is_some() {
        ctx.entities("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    for t in &targets {
        player_op(ctx, t, PlayerOp::Kill)?;
    }
    let msg = if targets.len() == 1 {
        tr("commands.kill.success.single", vec![targets[0].display_name().into()])
    } else {
        tr("commands.kill.success.multiple", vec![(targets.len() as i32).into()])
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}
```

Register it in the sorted `HANDLERS` table in `commands/mod.rs`, keyed by
root literal. The table must stay sorted because lookup is a binary
search. A root without a handler still parses exactly. Running it resolves
its entity arguments, which reports vanilla `argument.entity.notfound.*`
when nothing matches. It then fails with `command.failed`.

The graph already has every vanilla literal and argument. A handler never
declares syntax, permission levels or argument types.

## Reading arguments

Arguments are typed `args::Value`s, looked up by node name:

| Accessor | Parser ids |
| --- | --- |
| `ctx.int("count")` | `brigadier:integer`, `time` (ticks) |
| `ctx.float(..)`, `ctx.bool(..)` | `brigadier:float`, `brigadier:bool` |
| `ctx.str(..)` | strings, identifiers, `objective`, `team`, raw items |
| `ctx.position("location")` | `vec3`, `block_pos`, `vec2`, `column_pos`, `rotation`, resolved against the source position and rotation, `~` and `^` included |
| `ctx.players(..)`, `ctx.entities(..)`, `ctx.player(..)`, `ctx.entity(..)` | `entity` (vanilla `EntityArgument.get*` errors) |
| `ctx.arg(..)` | anything else (`Value::Component`, `Nbt`, `IntRange`, `ScoreHolder`, `Message`, `Color`, ...) |
| `ctx.literal("set")` | true when that literal was taken below the root literal |
| `ctx.raw(..)` | the argument exactly as typed |

Selectors resolve against online players. Each player has a lock-free
`ops::PlayerCell` with position, rotation, world and game mode, published by
its connection. SmolMC has no command-visible non-player entity directory
yet. `@e`, `@n` and `type=` therefore select players only.

## Feedback

Use the source-aware methods; they implement `CommandSourceStack`:

- `ctx.success(msg, broadcast)` follows `sendSuccess`. The source gets the
  message when `send_command_feedback` holds. With `broadcast`, other online
  operators get `chat.type.admin` (gray italic), and the server log gets the
  line when `log_admin_commands` holds. The console's own messages go to
  stderr.
- `ctx.failure(msg)` follows `sendFailure` and wraps the message in a red
  empty component.
- `ctx.system(msg)` follows `sendSystemMessage`.
- `ctx.tell(&target, &msg)` and `ctx.send_to(&target, packet)` reach another
  player. A packet for the source player goes straight into its own reply
  batch. Any other player gets it through that connection's notice queue.

Build messages with `commands::tr(key, args)` and
`smolmc_protocol_777::text::Component`. Primitive arguments such as
`i32`, `i64` and `&str` stay primitive NBT tags, as
`TranslatableContents` requires. `Target::display_name()` and
`Source::display_name()` give the vanilla player name component, with
`/tell` suggestion, entity hover and insertion. The encoder writes compound
keys in Java `HashMap` order and wraps mixed lists. Its output matches
stock bytes; `commands/tests.rs` compares it against captures.

## Acting on the world and players

Handlers are synchronous. They act through the existing control paths:

- `player_op(ctx, &target, PlayerOp::...)` covers game mode, items, effects,
  teleports, kill and clear.
- `world_op(ctx, WorldOp::...)` covers time, mobs, the bridge sidebar and
  boss bars. It goes to the source's world task.
- `ctx.svc.worlds` and `ctx.svc.commands` give the world catalog, operators,
  boss bars and the server scoreboard.
- `ctx.svc.commands.scores` is the server-wide vanilla scoreboard
  (`commands/scoreboard.rs`): objectives, scores, display slots, teams and
  entity tags. `Board::edit` runs a closure under its lock and broadcasts
  the packets it queued before releasing it: the source's go into its own
  reply ahead of the feedback, every other player's into its notice queue.
  `Board::read` is the read-only form. Use `State::access` and
  `State::set` to change a score the way `ScoreAccess` does, so vanilla's
  sync rules hold. Never call `select` or other selector code inside the
  closure, because selectors read the scoreboard for `team=`, `tag=` and
  `scores=`.

A handler that needs state owned by a world task pushes a `Deferred` with a
`oneshot` receiver and returns. `/time` uses `WorldOp::QueryClock` this way.
The connection awaits the reply with a bounded timeout, then runs the
continuation (`finish_clock`). The console path spawns a task for it. Add
a `Deferred` variant and its completion in `Service::complete_commands`.

## Permissions and operators

- `Service::grant_operator(name, level)`, `revoke_operator(name)`,
  `set_operator_level(level)` and `load_operators(path)` manage operators.
  `load_operators` reads a vanilla `ops.json` and keeps it updated. The
  server binary exposes them as `--ops-file`, `--op-permission-level` and
  `--console`.
- A connection reads its level from a connection-local copy, so the command
  path takes no lock for it. Operator changes reach the connection through a
  `watch` channel. The connection then sends `EntityEvent(24 + level)` and
  that level's tree (`PlayerList.sendPlayerPermissionLevel`).
- `/op` and `/deop` use the vanilla feedback, and `op`/`deop` require level 3.
- Selectors need level 2 (`Permissions.COMMANDS_ENTITY_SELECTORS`).
  Commands are throttled by vanilla's `commandSpamThrottler`, +20 per
  command and -1 per tick with a threshold of 200. Operators are exempt.

## Policy for non-vanilla commands

- Bridge commands (`Service::register_command`, Java SDK) are spliced into a
  player's tree as extra root literals, each with a greedy `args` argument.
  This happens only when bridge commands exist, so the join tree is
  otherwise the captured vanilla tree. A bridge name equal to a vanilla root
  is never advertised, and vanilla parsing wins.
- SmolMC-only commands (`EXTRAS`, currently `/world`) are never advertised.
  The trees stay byte-identical to vanilla. They are dispatched before
  `command.unknown.command`, only to sources at level 2 or higher.
- SmolMC-only replies keep their `[System]` prefix, because no vanilla key
  exists for them.

## Limits

- Brigadier tries argument children in packet order, which is the
  dispatcher's insertion order.
- `execute` runs in `commands/exec.rs` (`BuildContexts` model): one cost
  per modifier stage and per execution against `max_command_sequence_length`,
  `command.forkLimit` against `max_command_forks`, silent errors once a
  stage forks, and `store` callbacks chained in order. Selectors see
  players only, so `as`/`at`/`if entity` fork over players; `summon`,
  `on`, `if biome|items|stopwatch` are not modelled. The limits
  (`max_command_forks`, `max_command_sequence_length`,
  `max_block_modifications`) are read from the source world's game rules
  (`crate::gamerules`) each time a command runs, so `/gamerule` changes
  apply at once. `execute if|unless score` and `execute store ... score`
  use the server scoreboard (`ctx.svc.commands.scores`) and the holder
  resolution of `/scoreboard`; stores go through `Board::edit`, so their
  packets are queued and flushed like `/scoreboard players set`.
- `/setblock`, `/fill` and `/clone` (`commands/blocks.rs`) read under one
  catalog lock and commit through `Worlds::submit_terrain` in
  `MAX_EDIT_BATCH` transactions; feedback follows the commit
  (`Deferred::Blocks`). Loaded chunks are the stored terrain plus every
  column within `VIEW_RADIUS` of a player; blocks outside the stored
  terrain cannot be placed (`command.failed`).
- `/data` (`commands/data.rs`) covers storage (in memory) and player
  reads; block entities fail with `command.failed`. `/datapack`,
  `/function` and `/reload` (`commands/packs.rs`) model only the built-in
  `vanilla` pack and the three feature packs; no data packs load.
- SNBT errors use approximate keys (`argument.nbt.*`, `snbt.parser.*`,
  `parsing.expected`).
- Parse-time registry checks cover the registries SmolMC knows:
  `resource` for entity types, mob effects, timelines and world clocks;
  item and block ids; particles; selector `type=`.
- `send_command_feedback` and `log_admin_commands` come from the source
  world's game rules (`crate::gamerules`, set by `/gamerule`). The
  property `broadcast-console-to-ops` keeps its vanilla default.
- `/damage` (`commands/combat.rs`, `crate::damage`) applies vanilla
  `Player.hurtServer` on the target's world task and replies through
  `Deferred::Damage`: the damage type's tags (generated from
  `data/minecraft/{damage_type,tags/damage_type}` into
  `damage_catalog.rs`), game-rule and creative/spectator invulnerability,
  difficulty scaling, `damages_helmet`, the hurt cooldown, armor,
  resistance, absorption and food exhaustion, the exact `DamageEvent`
  (causing, direct, source position), knockback, hurt sound and kill
  credit. A death from an attributed hit sends the vanilla death message
  (`DamageSource.getLocalizedDeathMessage`, the intentional-game-design
  link, `.player` kill credit within 100 ticks, `.item` with the causing
  player's custom-named main hand) as `PlayerCombatKill` and as system chat
  to every player of the world. Targets and `by`/`from` entities are
  players only. Fall-variant messages ignore fall history.
- Item arguments (`item_stack`) parse their `[component=value, !component]`
  list at parse time (`commands/item_arg.rs`, `ItemParser` errors). The
  values of `custom_data`, `max_stack_size`, `max_damage`, `damage`,
  `unbreakable`, `custom_name`, `item_name`, `minimum_attack_charge`,
  `lore`, `rarity`, `enchantments`, `stored_enchantments`, `repair_cost`,
  `enchantment_glint_override`, `intangible_projectile`,
  `damage_resistant`, `weapon` and `blocks_attacks` are converted to their
  network form and kept on the stack
  (`smolmc_protocol_777::components`); other component types are parsed
  and dropped. `/give` and `/item replace entity <targets> <slot> with`
  create such stacks; `/item` block targets, `from` sources and `modify`
  fail with `command.failed`. World saves (`SMOLWS0x`) still store only id,
  count and damage: other components are lost across a restart.
- `/enchant` follows `EnchantCommand` (max level, supported items,
  exclusive sets, level 0) with the data in `enchant_catalog.rs`. The
  `incompatible` and `itemless` arguments are the hover name component and
  the player name instead of vanilla's English `getString()` text.
- `/summon` creates the six SmolMC mobs (NBT ignored) and, through the
  world's entity simulation (`replication/entities.rs`,
  `WorldOp::Summon`, feedback after the world replies), `tnt` (`fuse`,
  `Motion`), `lightning_bolt` (life and flashes, 5 `lightning_bolt` damage
  to players in its strike box; no fire blocks, rods or conversions),
  `snowball`, `egg`, `ender_pearl` and `arrow` (`Motion`). Every other
  entity type fails with `commands.summon.failed`.
- `/random`, `/stopwatch`, `/version`, `/transfer`, `/playsound`,
  `/stopsound` and `/stop` are in `commands/misc.rs`. Random sequences
  and stopwatches are server-wide and in memory (vanilla saves them in
  saved data). `/random` draws from one server RNG, not from per-level or
  per-sequence vanilla streams (values are not protocol-visible). `/stop`
  sends `commands.stop.stopping`, disconnects every player with
  `multiplayer.disconnect.server_shutdown` and resolves
  `Service::stop_requested`, which the server binary treats like SIGTERM.
- `/time` addresses the overworld or End clock (`of <clock>`, else the
  source dimension's default clock; the Nether has none) and supports
  `rate`.
