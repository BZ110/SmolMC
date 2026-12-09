# `server.properties`

SmolMC reads the vanilla 26.3 dedicated-server settings file, the same way
vanilla does. Source: `unz/net/minecraft/server/dedicated/`
(`DedicatedServerProperties.java`, `Settings.java`) and
`unz/net/minecraft/server/Main.java`. Code: `crates/sessions/src/properties.rs`,
`Service::configure_properties` (`crates/sessions/src/lib.rs`),
`crates/server/src/main.rs`.

## Loading and saving

- The file is `server.properties` in the working directory, or the path
  given with `--properties PATH`.
- It uses the Java `Properties` format: `key=value`, `key:value` or
  `key value`, `#`/`!` comments, `\` line continuations, `\uXXXX` and
  `\t \n \r \f` escapes. It is read as UTF-8, with an ISO-8859-1
  fallback, as vanilla does.
- Loading never fails. A missing or unreadable file counts as empty. A value
  that does not parse falls back to its default. A boolean is true only for
  `true` (any case), as with Java's `Boolean.valueOf`.
- On every start SmolMC writes the file back, as vanilla's
  `DedicatedServerSettings.forceSave` does. The file starts with
  `#Minecraft server properties` and a date line (SmolMC writes the date in
  UTC), then lists every key sorted by name with Java escaping. Known keys
  are written in normalised form, and missing keys get their defaults.
  Unknown keys and their values are kept as they are. The legacy keys
  `announce-player-achievements` and `resource-pack-hash` are dropped, as
  vanilla drops them.
- Some commands save the file again, like vanilla's
  `DedicatedServerSettings.update`: `/difficulty` (and the client's
  difficulty button), `/defaultgamemode`, `/whitelist on|off` and
  `/setidletimeout`.
- Command-line options override the file and are never written to it:
  `--bind IP:PORT` overrides `server-ip` and `server-port`,
  `--op-permission-level` overrides `op-permission-level`, and
  `--gamemode survival|creative|adventure|spectator` overrides `gamemode`.
- At startup SmolMC logs one line with `not_honoured=` and every key it
  keeps but does not use yet. With `online-mode=false` it logs a warning.

## Keys

"Honoured" means SmolMC acts on the value. "Kept" means SmolMC parses the
key, keeps it, writes it back and reports it at startup, but does not use
it yet. Defaults are vanilla 26.3 defaults. Where SmolMC's default differs,
the row says so and gives the reason.

| Key | Vanilla default | SmolMC |
| --- | --- | --- |
| `accepts-transfers` | `false` | Kept. SmolMC refuses every transfer handshake. |
| `allow-flight` | `false` | **Honoured.** With `true`, no player is kicked for floating. With `false`, a survival or adventure player whose accepted moves report floating (`clientIsFloating`: not moving down by more than 1/32, nothing below, only air around the box) is disconnected with `multiplayer.disconnect.flying` on the 81st player tick (`tickPlayer`). Creative and spectator players are exempt. |
| `broadcast-console-to-ops` | `true` | Kept. |
| `broadcast-rcon-to-ops` | `true` | Kept (no RCON). |
| `bug-report-link` | empty | Kept. |
| `chat-spam-threshold-seconds` | `10` | Kept. |
| `command-spam-threshold-seconds` | `10` | Kept. |
| `difficulty` | `easy` | **Honoured.** On every start each world gets this difficulty, as with vanilla's `forceDifficulty`. Names or ids are accepted, and ids wrap modulo 4. `/difficulty` saves the new value to the file. |
| `enable-code-of-conduct` | `false` | Kept. |
| `enable-jmx-monitoring` | `false` | Kept. |
| `enable-query` | `false` | Kept (no query protocol). |
| `enable-rcon` | `false` | Kept (no RCON). |
| `enable-status` | `true` | **Honoured.** With `false`, status pings get no answer. |
| `enforce-secure-profile` | `true` | Kept. SmolMC never validates chat profile keys, so it behaves as `false`. |
| `enforce-whitelist` | `false` | **Honoured.** With the whitelist on, `/whitelist on`, `/whitelist reload` and `/whitelist remove` disconnect online players who are not on it (`multiplayer.disconnect.not_whitelisted`), as `kickUnlistedPlayers` does. |
| `entity-broadcast-range-percentage` | `100` | **Honoured.** It scales every entity tracking range (`getScaledTrackingDistance`: `percentage * range / 100`). Ranges (`EntityType.clientTrackingRange`, in blocks): players 512, mobs 160 (vanilla monsters use 128), dropped items 96, each capped at the viewer's view distance times 16 and limited to chunks the viewer holds. Values clamp to 10..1000. Vanilla fails to start on a non-number; SmolMC uses 100. |
| `force-gamemode` | `false` | Kept. Returning players keep their saved game mode. |
| `function-permission-level` | `2` | Kept. |
| `gamemode` | `survival` | **Honoured.** This is the default game mode of every world (`worldData.setGameType`). Names or ids are accepted. An unknown name or id means survival. `/defaultgamemode` saves the new value. A missing key means `survival`, as in vanilla, for every world profile, and is written back as `gamemode=survival`. PvP arenas (M3/M4B), read-only imports and the plain build world, which used to default to adventure or creative here, now need `gamemode=adventure` (or `creative`) in the file or `--gamemode adventure` on the command line. Library services that never read a file (`Service::new` and the other constructors, the workspace tests and the vanilla-likeness harness) keep their per-profile mode. |
| `generate-structures` | `true` | Kept (no structure generation). |
| `generator-settings` | `{}` | Kept. Use `--generate flat\|void\|islands` or `--import-world`. |
| `hardcore` | `false` | Kept. SmolMC has no hardcore mode yet. |
| `hide-online-players` | `false` | Kept. SmolMC's status ping never includes a player sample, so players are always hidden. |
| `initial-disabled-packs` | empty | Kept. |
| `initial-enabled-packs` | `vanilla` | Kept. |
| `level-name` | `world` | Kept. Use `--world-save` and `--import-world`. |
| `level-seed` | empty | Kept. |
| `level-type` | `minecraft:normal` | Kept (lowercased, as vanilla does). Use `--generate`. |
| `log-ips` | `true` | Kept. |
| `management-server-allowed-origins` | empty | Kept (no management server). |
| `management-server-enabled` | `false` | Kept. |
| `management-server-host` | `localhost` | Kept. |
| `management-server-port` | `0` | Kept. |
| `management-server-secret` | random | Kept. SmolMC writes it empty because it has no management server. |
| `management-server-tls-enabled` | `true` | Kept. |
| `management-server-tls-keystore` | empty | Kept. |
| `management-server-tls-keystore-password` | empty | Kept. |
| `max-chained-neighbor-updates` | `1000000` | Kept. |
| `max-players` | `20` | **Honoured.** It is the cap shown in Login, in the status ping and in `/list`. Logins are refused with `multiplayer.disconnect.server_full` once the player list holds this many players, unless the profile's `ops.json` entry has `bypassesPlayerLimit` (`PlayerList.canPlayerLogin`). SmolMC also has a fixed internal limit of 512 sessions (`PLAYER_CAPACITY`). |
| `max-tick-time` | `60000` | Kept (no watchdog). |
| `max-world-size` | `29999984` | **Honoured.** It sets the world border's absolute maximum (`WorldBorder.setAbsoluteMaxSize`): the bounds clamp and the `InitializeBorder` field. Values clamp to 1..29999984. |
| `motd` | `A Minecraft Server` | **Honoured.** It is the status-ping description and the `ServerData` message. |
| `network-compression-threshold` | `256` | **Honoured.** It is the Set Compression threshold. A negative value turns compression off. |
| `online-mode` | `true` | Honoured for `true` only. SmolMC always verifies accounts with Mojang. With `false` it logs a warning and still verifies. |
| `op-permission-level` | `4` | **Honoured.** It is the level `/op` grants, clamped to 0..4. `--op-permission-level` overrides it. |
| `pause-when-empty-seconds` | `60` | Kept. SmolMC worlds do no work while empty. |
| `prevent-proxy-connections` | `false` | Kept. |
| `query.port` | `25565` | Kept. |
| `rate-limit` | `0` | Kept. SmolMC's connection limits use `--connection-rate` and `--per-ip-rate`. |
| `rcon.password` | empty | Kept. |
| `rcon.port` | `25575` | Kept. |
| `region-file-compression` | `deflate` | Kept. SmolMC saves in its own format. |
| `require-resource-pack` | `false` | Kept. |
| `resource-pack` | empty | Kept. |
| `resource-pack-id` | empty | Kept. |
| `resource-pack-prompt` | empty | Kept. |
| `resource-pack-sha1` | empty | Kept. |
| `server-ip` | empty | **Honoured.** It is the bind address (an IP address or a host name). **SmolMC default:** if empty, SmolMC binds loopback `127.0.0.1`, not every interface, under SmolMC's loopback-first security policy. Set `server-ip=0.0.0.0` to listen everywhere. `--bind` overrides it. |
| `server-port` | `25565` | **Honoured.** It is the bind port (0..65535). `--bind` overrides it. |
| `simulation-distance` | `10` | **Honoured** for the Login packet (`getSimulationDistance`). SmolMC worlds are small and zero-idle, so it does not yet limit which chunks simulate. |
| `spawn-protection` | `16` | **Honoured.** It is the radius around the world spawn in which non-operators cannot place, use or start breaking blocks (`DedicatedServer.isUnderSpawnProtection`). Distance is the larger of the x and z distances to the spawn. Protection is off while the operator list is empty or when the radius is 0 or less. Every operator is exempt, whatever its level. A refused action sends a red `build.spawn_protection` overlay and the vanilla block resends and acknowledgement. The spawn is the configured arena spawn, or the position from `/setworldspawn`. |
| `status-heartbeat-interval` | `0` | Kept (no management server). |
| `sync-chunk-writes` | `true` | Kept. |
| `text-filtering-config` | empty | Kept. |
| `text-filtering-version` | `0` | Kept. |
| `use-native-transport` | `true` | Kept. |
| `view-distance` | `10` | **Honoured.** It is advertised raw in Login. Each player's chunk view uses `clamp(client request, 2, clamp(view-distance, 2, 32))` (`ChunkMap.getPlayerViewDistance`); the client's request comes from `ClientInformation` (2 until one arrives) and is re-applied on every later `ClientInformation` without a `SetChunkCacheRadius`. The tracked chunks are vanilla's cylinder with its one-chunk buffer (`ChunkTrackingView.isWithinDistance`, 7x7 at distance 2, 329 chunks at 8), sent nearest first, forgotten x-major. Entities are tracked in sent chunks within the player's view distance on both axes (vanilla caps the tracking range at `viewDistance * 16`). Per-player cost: a fixed 600-byte view (toroidal sent-chunk bitset), no allocation per chunk. |
| `white-list` | `true` | **Honoured.** It is the initial whitelist state. Operators bypass it. `/whitelist on\|off` saves it. **SmolMC default:** `false`. SmolMC does not yet store `whitelist.json`, so the whitelist starts empty on every start, and a default of `true` would admit only operators. |

Keys that older versions had but 26.3 does not read are kept and reported
as not honoured. Examples are `pvp`, `allow-nether`, `spawn-monsters` and
`enable-command-block`. Most of them are game rules in 26.3 (`/gamerule pvp`,
`spawn_monsters`, `command_blocks_work`, and so on), and SmolMC supports
those through `/gamerule`.

## SmolMC options

| Option | Default | Meaning |
| --- | --- | --- |
| `--item-patch-capacity N` | `4096` | How many distinct item component patches (enchantments, custom names and the other components of `docs/COMMAND_CORE.md`) the process keeps, 16..65535. Vanilla has no such limit. Stacks share a patch when their components are equal. When the table is full, a command that would create a new distinct patch fails with `command.failed` and a creative-mode slot with one is refused. |
| `--join-attack-charge TICKS` | `0` (vanilla) | Attack-strength ticks credited to a player who has not attacked since joining or respawning (0..20). Vanilla's `Player.attackStrengthTicker` starts at 0 with the entity, so a hit right after joining is weak. `20` restores SmolMC's earlier arena behaviour, where the first hit was always fully charged. Library: `Service::configure_join_attack_charge`. |

## Library defaults

`Service::new` and the other constructors do not read a file. They start
with `max-players` 20 and `motd` "A Minecraft Server", spawn protection
off, the whitelist off, compression at 256, `allow-flight` false, and view
and simulation distance 2 (`properties::LIBRARY_VIEW_DISTANCE`, SmolMC's
accepted M1-M4B arena radius; the server binary's `server.properties`
default is vanilla's 10). Only the server binary
applies `server.properties`, through `Service::configure_properties`. The
vanilla-likeness harness uses these library defaults. They match the stock
reference profile in `scripts/vanilla_likeness/reference_server.py`
(`spawn-protection=0`, `white-list=false`, every other key at its vanilla
default), and the harness Login reports the same `max-players` as
production.

## World behaviour tuned by game rules

These behaviours follow vanilla 26.3 and are tuned with vanilla game rules
(`/gamerule`, saved in the world's `level.smol` sidecar), not with
`server.properties` keys:

- Sleeping (`replication/sleep.rs`): `players_sleeping_percentage`
  (default 100; above 100 nights cannot be skipped), `advance_time` (the
  skip moves the clock only while it is true) and `advance_weather` (a
  skipped night clears rain only while it is true). Beds follow
  `BedRule.CAN_SLEEP_WHEN_DARK`: sleeping needs sky darkness 4 or more
  from the `day` timeline and the rain and thunder levels. Spawn
  protection still applies to bed use.
- World clocks (`/time`): the overworld and End clocks run independently
  once either is changed (`/time of <clock>`), `/time rate` sets a clock's
  rate (1.0E-5 to 1000), and `advance_time false` freezes both and sends a
  full clock sync.

**SmolMC deviation:** vanilla creates a level with both clocks at 0.
SmolMC worlds start at day time 6000 (the static arena noon), and a
survival world's clock starts running from 6000 on its first join. The
save format selection (`world_save`) treats a clock far from 6000 as
custom, so changing the start would change which checkpoint format new
saves use; that needs a maintainer decision.

## Level data in checkpoints (`level.smol`, `SMOLGR02`)

A checkpoint (`--world-save`) writes the world's level data next to
`world.smol` in the `level.smol` sidecar, as vanilla keeps it in
`level.dat` and the saved-data files: changed game rules and the
difficulty lock (as `SMOLGR01` did), plus the weather timers and flags
(`WeatherData`), the world border settings with the remaining lerp
(`WorldBorder.Settings`), the game time and both world clocks
(`ServerClockManager`). `SMOLGR02` replaced `SMOLGR01`; a `SMOLGR01`
sidecar still loads (rules only), and a checkpoint taken by a build
without level data falls back to the old behaviour. The world save
format itself (`SMOLWS08`) is unchanged. Rolling back to an older build
means deleting `level.smol` (game rules then return to their defaults).
- Nether portal frames (`replication/portal.rs`): fire placed inside an
  empty obsidian frame (interior 2..21 wide, 3..21 high, corners
  optional) by flint and steel, `/setblock`/`/fill` or
  `Service::edit_terrain` becomes `nether_portal` blocks
  (`PortalShape`), and a changed frame block removes the whole portal
  (`NetherPortalBlock.updateShape`). SmolMC has no Nether level yet, so
  entering a portal does not travel.
