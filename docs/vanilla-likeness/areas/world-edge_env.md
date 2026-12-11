# World: time, clocks, weather, sleeping, world border (`edge_env`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_env_*.rs`
(`edge_env_support`, `edge_env_time`, `edge_env_weather`, `edge_env_sleep`,
`edge_env_border`).
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_env -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> ... vanilla_likeness::world::edge_env -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/world-env`, 2026-12-08. Deepens
`world/weather.rs`, `weather_deep.rs`, `world_border.rs`, the time rows of
`session.rs` / `commands_matrix.rs` / `commands_deep.rs` /
`gamerules_modes.rs`, `survival/beds.rs` and the sleep rows of
`multiplayer_races.rs`; nothing those assert is repeated.

## STATUS

Complete. The `world::edge_env` shard compiles in the isolated copy with
no warnings. 52 SmolMC-side tests (51 scenarios + the weather-port self
check): 1 pass (`edge_env_weather_model_self_check`), 51 fail (38 at the
operator gate, 13 on behaviour; see Defects). 51 stock witnesses: all 51
have passed against vanilla 26.3 (see Stock witness results; 3 needed an
`INFRA:` catch-up rerun, 2 expectations and 2 fixtures were corrected from
source before their final runs). No existing test or shared harness file
was edited.

Files: `world/edge_env_support.rs` (dual macro, op/command helpers,
translation decoding, clock helpers, `Wx` weather port, exact-tick driver),
`world/edge_env_time.rs` (9 scenarios), `world/edge_env_weather.rs` (8),
`world/edge_env_sleep.rs` (19), `world/edge_env_border.rs` (15).

## How expectations were derived

Only `unz/net/minecraft` and `unz/data/minecraft`. Each scenario runs on
both backends through one function (`dual!` in `edge_env_support`): a SmolMC
`#[tokio::test]` and an `#[ignore]`d stock witness against unmodified
vanilla 26.3 (stock is `tick freeze`d right after start, so clocks, weather
and border lerps only move through `tick step`). Weather expectations come
from `edge_env_support::Wx`, a bit-faithful port of
`ServerLevel.advanceWeatherCycle` + `Level.isRaining/getRainLevel/
getThunderLevel` (f32 arithmetic, `Mth.lerp`, `Mth.clamp`); RNG-sampled
timers are replaced by a sentinel and every scenario ends long before the
smallest sampled value (3600) could expire. Player-tick mechanics (sleep
counter, damage cooldown) use an exact-tick driver (stock tick rate 4,
console round trips as tick boundaries), re-implemented from
`combat/pvp_support.rs` because that module is private to `combat`.
Translation arguments are compared by key and value (numbers by value,
since the client renders Integer/Long/Float/Double with `String.valueOf`).

### Traps found while tracing (each changes an expected value)

- **26.3 `/time` is clock based.** `TimeCommand` has `set <time>|<marker>`,
  `add`, `pause`, `resume`, `rate`, `query time|<timeline> [repetition]`,
  `query gametime`, and the same under `/time of <clock>`. There is no
  `query daytime` / `query day` literal: `day` is the timeline
  `minecraft:day`, and `daytime` fails with
  `argument.resource.not_found[minecraft:daytime,minecraft:timeline]`.
- **Markers move forward, never backward**: `ClockTimeMarker
  .resolveTimeToMoveTo` adds `durationToNext` (a zero duration becomes a
  full period), so `set day` at 18000 gives 25000, not 1000. Hidden markers
  (`wake_up_from_sleep`, `roll_village_siege`, `show_in_commands=false`)
  are still settable.
- **`ServerClockManager.modifyClock` broadcasts SetTime on every call**,
  including `moveToTimeMarker` that ends `NOT_MOVED`
  (`already_at_time_marker`) or `NO_TIME_MARKER_FOUND`. `setTotalTicks`,
  `setPaused`, `setRate` throw their same-value errors *before*
  `modifyClock`, so those failures send nothing. `add 0` succeeds.
- **Brigadier branch choice on `/time set`**: `time` (TimeArgument) and
  `timemarker` (IdentifierArgument) both parse `1d` / `1000` / `0.5d`; the
  first child (`time`) wins. When TimeArgument fails (`-1`: below 0,
  `1x`: invalid unit) the identifier branch still parses, so vanilla
  replies `commands.time.no_time_marker_found[minecraft:-1,...]`, not
  `argument.time.tick_count_too_low` / `invalid_unit`.
- `time add` clamps at 0 (`max(total + ticks, 0)`); `packNetworkState`
  sends rate 0 while paused or `advance_time=false`, even after `/time rate`.
- **Full sync carries both clocks** (`minecraft:overworld`,
  `minecraft:the_end`), and the End clock ticks with the overworld one.
  Existing tests that read `clocks[0]` of a full sync rely on map order;
  the new helpers resolve clock ids through the `world_clock` registry.
- **`/weather` has no `infinite` in 26.3** (`WeatherCommand`: duration is
  `TimeArgument.time(1)`); `clear infinite` fails with
  `parsing.float.expected`.
- **`setWeatherParameters` sets `thunderTime = rainTime`.** Consequences
  (all stock-confirmed): `/weather rain N` stops rain *and starts thunder*
  on tick N; `/weather rain 0.03s` (= 1 tick) never raises the rain level,
  it only starts a thunder ramp; `/weather clear N` forces both timers to
  1, so on tick N+1 rain *and* thunder start together.
- START_RAINING after `/weather rain` from clear is on **tick 20**, not 21:
  twenty `+0.01F` steps give `0.20000002F > 0.2`.
- Packet order on a rain flip: `7, [8], 1|2, 7, 8` (dimension broadcast of
  the changed levels, then the flip block re-sending both raw levels).
- Join sync sends `getThunderLevel(1)` = thunder * rain, not the raw
  thunder level, and nothing while `rainLevel <= 0.2`.
- **Sleep checks order**: range and obstruction are checked before
  `setRespawnPosition`; bed rule (`no_sleep`) and monsters (`not_safe`)
  after it, so those two problems still send `block.minecraft.set_spawn`.
- **The night is skipped on tick 101**, not 100: the level phase checks
  `sleepCounter >= 100` before the player ticks of the same server tick.
  The wake animation is `ClientboundAnimatePacket` action `WAKE_UP = 0`.
- **A daytime thunderstorm allows sleeping, rain does not**: weather layers
  of `WeatherAttributes` lower sky light to 9.199 (thunder) / 11.5625
  (rain) at noon; `isDarkOutside` needs `skyDarken = (int)(15 - light) >= 4`.
- **Border damage lands every 10 ticks, not 20**: the cooldown is set to 20
  per hit and equal damage is refused only while it is `> 10`
  (`ServerPlayer.tick` lowers it once per tick).
- **Border-adjusted spawn is advertised but not used for placement**:
  `getWorldBorderAdjustedRespawnData` changes `SetDefaultSpawnPosition`
  (stock sent (100, 64, 100)), but `PrepareSpawnTask` places new players
  around the raw world spawn (radius forced to 1 when the spawn is outside
  the border), so the joiner stood at (-0.5, 64, -0.5), outside the border.
  My first expectation (spawn inside) was wrong; corrected from source and
  confirmed by stock.
- `/worldborder` arguments: `set`'s distance is `doubleArg(+-5.9999968E7)`,
  so `set 60000000` fails in parsing (`argument.double.big`) and
  `set.failed.big` is only reachable through `add`. Damage/buffer are
  floats compared with stored doubles: the default amount `0.2` is not
  `(double) 0.2F`, so the first `damage amount 0.2` *succeeds*. Centres are
  floats: `center 29999985.0 0.5` rounds to `29999984.0F`. Feedback uses
  Java `%.Nf` (HALF_UP: 10.25 -> "10.3", 20.5 -> "21", 0.125 -> "0.13").
- Damage amount / buffer changes send no packet; a lerp ending sends no
  packet; `add` uses the current interpolated size and the remaining lerp
  time; a mid-lerp `set` equal to the interpolated size is `nochange`.
- Stock harness: console `setblock` before any player joined fails with
  "That position is not loaded" (beds are placed after the first join);
  exact-tick results must be read before `end_exact` (players keep ticking
  in real time on a frozen server; reading later added a 5th border hit).

## Coverage

| Mechanic | Vanilla source | Tests (`edge_env_*`) | Boundaries / variants |
| --- | --- | --- | --- |
| Join clock full sync | `PlayerList.sendLevelInfo`, `ServerClockManager.createFullSyncPacket` | `time_join_full_sync_has_both_clocks` | both clocks, rate 1, partial 0, equal totals |
| `/time set <ticks>` + same value | `TimeCommand.setTotalTicks` | `time_set_absolute_then_same_value_fails` | single-clock SetTime to op and non-op peer; failure sends nothing |
| `/time set <marker>` | `ClockTimeMarker`, `ServerClockManager.moveToTimeMarker`, `timeline/day.json` | `time_set_markers_move_forward` | 4 public markers, next-day wrap, same marker, 2 hidden markers, unknown marker, `-1` |
| TimeArgument units | `TimeArgument.parse` | `time_set_units_and_rounding`, `time_add_clamps_at_zero_and_accepts_units` | d/s/t/none, 0.5d, rounding 2.6, `1x`, negative add, clamp 0, add 0 |
| `/time query` | `TimeCommand.query*`, `Timeline.getCurrentTicks/getPeriodCount` | `time_queries_cover_every_timeline` | all 4 timelines (periodic and not), repetition, gametime, `daytime` |
| pause / resume / rate | `TimeCommand.setPaused/setRate`, `ServerClockInstance.tick` | `time_pause_resume_and_rate` | double pause/resume, rate while paused, rate 2 / 0.5 partial ticks, float bounds |
| `/time of <clock>` | `ResourceArgument.getClock` | `time_of_end_clock_is_independent` | End-only sync, wrong timeline, no End markers, unknown clock |
| `advance_time` | `MinecraftServer.onGameRuleChanged`, `ServerClockManager.tick` | `time_advance_time_gamerule_full_sync_and_freeze` | full sync rate 0/1, frozen clock, set while frozen |
| Weather timers + ramps | `ServerLevel.advanceWeatherCycle`, `MinecraftServer.setWeatherParameters` | `weather_rain_100_ramps_then_flips_to_thunder`, `weather_thunder_30_ends_both_levels_together`, `weather_clear_20_then_storm_starts_on_tick_21`, `weather_rain_1s_equals_20_ticks` | every tick's packets vs model, flip ticks, order |
| `/weather` arguments | `WeatherCommand`, `TimeArgument` | `weather_duration_units_bounds_and_infinite` | 0, 0.02s, 0.03s (1 tick), 1s, `infinite`, bad unit |
| `advance_weather` | `GameRules.ADVANCE_WEATHER` | `weather_advance_weather_false_freezes_timers` | duration never expires |
| Join weather sync | `PlayerList.sendLevelInfo` | `weather_join_mid_ramp_uautomated non-author review session_and_scaled_thunder` | below 0.2, scaled thunder |
| Lightning (negative) | `ServerLevel.tickThunder` | `weather_plain_rain_never_spawns_lightning` | rain without thunder |
| Sleep range | `ServerPlayer.isReachableBedBlock` | `sleep_range_dx_3_0_sleeps`, `sleep_range_dx_3_1_too_far` | dx 3.0 / 3.1, no spawn on too far |
| Obstruction | `ServerPlayer.bedBlocked`, `Player.freeAt` | `sleep_stone_above_{head,foot}_obstructed`, `sleep_glass_above_head_sleeps` | both halves, non-suffocating block |
| Monster box | `ServerPlayer.startSleepInBed` AABB 8/5 | `sleep_zombie_{inside_box_not_safe,outside_box_sleeps,feet_y69_sleeps,feet_y68_not_safe}` | x 10.79 / 10.81, feet 68 / 69, spawn set before not_safe |
| Bed rule + weather | `BedRule`, `WeatherAttributes` | `sleep_noon_thunder_allows_sleep`, `sleep_noon_rain_refuses_sleep` | thunder vs rain at noon |
| Occupied | `AbstractBedBlock.useWithoutItem` | `sleep_occupied_bed` | second player |
| Sleep status | `SleepStatus`, `ServerLevel.announceSleepStatus` | `sleep_status_{default_100,50,0,101}` | every percentage class, recipients |
| Skip timing | `ServerLevel.tick`, `Player.tick` | `sleep_skip_exactly_on_tick_101` | tick 100 vs 101, SetTime 24000, Animate 0 |
| Weather on wake | `ServerLevel.resetWeatherCycle` | `sleep_skip_resets_rain`, `sleep_skip_keeps_rain_without_weather_cycle` | advance_weather true/false |
| `/worldborder set` formats + lerp packets | `WorldBorderCommand.setSize/getSize` | `border_set_feedback_formats_and_lerp_packets` | HALF_UP %.1f/%.0f, grow/shrink, time 0, `0.5s` |
| set/add bounds | `WorldBorderCommand.setSize` | `border_set_and_add_bounds` | nochange, small (0.5, -3, 0.99), 1.0, big via add, double.big |
| add during lerp | `WorldBorder.MovingBorderExtent` | `border_add_during_lerp` | interpolated size + remaining time |
| Lerp end / mid-lerp set | `MovingBorderExtent.update` | `border_lerp_completion_and_midway_set` | no end packet, nochange at interpolated size |
| center | `WorldBorderCommand.setCenter`, `Vec2Argument` | `border_center_float_conversion_and_limits` | +0.5 centring, float rounding, far on X and Z |
| damage/warning settings | `setDamageAmount/Buffer`, `setWarning*` | `border_damage_and_warning_settings` | float vs double default, HALF_UP, int/float/time bounds, units |
| Movement | `Entity.collectAllColliders`, `isInsideCloseToBorder` | `border_outside_moves_freely_inside_blocked_on_negative_z` | outside free, min-Z wall |
| Border damage | `LivingEntity.baseTick`, `LivingEntity.hurtServer` | `border_damage_{buffer0_amount05,just_beyond_buffer_min1,exactly_at_buffer_none,amount_zero_none}` | cadence 10, `max(1,..)`, dist == 0, amount 0 |
| Spawn clamping | `Level.getWorldBorderAdjustedRespawnData`, `PrepareSpawnTask`, `PlayerSpawnFinder` | `border_spawn_packet_follows_border_placement_does_not` | advertised vs placed |
| Ender pearl | `CollisionGetter.clipIncludingBorder`, `ThrownEnderpearl.onHit` | `border_ender_pearl_stops_at_border` | pearl across the wall |
| Attack through border | `ServerGamePacketListenerImpl.handleInteract` | `border_attack_inside_block_hits`, `border_attack_outside_block_ignored` | target block x 4 / 5 |

Each row is one SmolMC test plus one `_stock` witness (51 scenarios), plus
the `edge_env_weather_model_self_check` unit test of the weather port.

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_env_<file>::<test> -- --nocapture` in an isolated copy. First failure only; later assertions are masked.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| WLD-edge_env-01 | MISSING (operator gate) | 38: all `edge_env_time_*` except `join_full_sync_has_both_clocks` (8), all `edge_env_weather_*` (8), all `edge_env_border_*` (15), `edge_env_sleep_{noon_thunder_allows_sleep, noon_rain_refuses_sleep, status_0, status_50, status_101, skip_resets_rain, skip_keeps_rain_without_weather_cycle}` (7) | `/time`, `/weather`, `/worldborder`, `/gamerule` are `LEVEL_GAMEMASTERS` (`TimeCommand`, `WeatherCommand`, `WorldBorderCommand`, `GameRuleCommand`); operators via `PlayerList.op` | `MISSING FUNCTIONALITY: cannot grant operator status` (no operator list / console source) |
| WLD-edge_env-02 | DISCREPANCY | `edge_env_time_join_full_sync_has_both_clocks` | join SetTime lists `minecraft:overworld` and `minecraft:the_end`, rate 1.0 (`ServerClockManager.createFullSyncPacket`, `packNetworkState`) | one clock only, `[(overworld, 6000, 0.0, 0.0)]`: End clock missing and rate 0.0 (clients see a stopped clock although time advances) |
| WLD-edge_env-03 | DISCREPANCY | `edge_env_sleep_{range_dx_3_0_sleeps, glass_above_head_sleeps, zombie_outside_box_sleeps, zombie_feet_y69_sleeps, occupied_bed, status_default_100, skip_exactly_on_tick_101}` (7) | clicking a bed at night puts the player to sleep (Pose SLEEPING, `LivingEntity.startSleeping`), the night is skipped only after 100 sleep ticks (`ServerLevel.tick`), spawn set with `block.minecraft.set_spawn` | no sleeping pose; on the click the server sends SetTime total 1000 at once plus literal chat "[System] Respawn point set." and "[System] Skipped to morning." (instant skip, untranslated text) |
| WLD-edge_env-04 | MISSING | `edge_env_sleep_{range_dx_3_1_too_far, stone_above_head_obstructed, stone_above_foot_obstructed, zombie_inside_box_not_safe, zombie_feet_y68_not_safe}` (5) | overlays `block.minecraft.bed.too_far_away` / `obstructed` / `not_safe` (`ServerPlayer.startSleepInBed`) | no overlay; the same instant skip as WLD-edge_env-03 happens regardless of range, roof or monsters |

## Open questions

- None on vanilla behaviour (every expectation has a passing stock
  witness). Brief corrections: 26.3 has no `/weather ... infinite`, no
  `/time query daytime|day` literals and no `do_daylight_cycle` /
  `do_weather_cycle` (the rules are `advance_time` / `advance_weather`);
  world-border damage is every 10 ticks, not 20; spawn clamping only
  changes the advertised spawn, not new players' placement.
- Possible inaccuracy in existing tests (not edited): several helpers
  (`commands_matrix::latest_clock_ticks`, `commands_deep`,
  `gamerules_modes`, `multiplayer_races`, `survival/beds.rs`) read
  `clocks[0]` of a SetTime. A full sync contains two clocks in `HashMap`
  order (`ServerClockManager.createFullSyncPacket`), so `clocks[0]` may be
  the End clock. While both clocks tick together the values coincide, but
  after `/time set` (overworld only) a later joiner's full sync differs
  per clock.

## Not yet covered (with reason)

- Natural weather durations (`RAIN_DELAY`, `RAIN_DURATION`,
  `THUNDER_DURATION` ranges) and `/weather` without a duration: only the
  guaranteed lower bound (>= 12000 / 3600 ticks) is checkable, which needs
  12000+ stepped ticks (10 min of stock time per witness); not run.
- Positive lightning during thunder: 1/100000 per chunk per tick
  (`tickThunder`), not usefully bounded.
- Snow/rain block effects (cauldron filling, snow layers, ice):
  `CauldronBlock.handlePrecipitation` and `ServerLevel.tickPrecipitation`
  are random-tick driven, so no bounded deterministic outcome.
- Exact sky-light thresholds for sleeping (about 12523 / 23460): depend on
  the timeline sampler's float interpolation; only clearly dark/bright
  times and the weather layers are asserted.
- Creative players ignoring the monster check, spectators not counted in
  `SleepStatus`, `ZombifiedPiglin.isPreventingPlayerRest`: not written for
  lack of time (each needs only a game-mode / mob variant of an existing
  scenario).
- `chat.type.admin` echo of `/time`, `/weather`, `/worldborder` to other
  operators: generic `CommandSourceStack` behaviour, not slice-specific.
- Border warning rendering: client-only.

## Stock witness results

51 witnesses (`VL_REFERENCE_ROOT=<repo> ... -- --ignored --test-threads=2`), 2026-12-08:

- Time (9): run 1, 9/9 passed first time (110 s).
- Weather (8): run 1, 8/8 passed first time (131 s).
- Border (15): run 1, 12/15. `damage_buffer0_amount05` and
  `damage_just_beyond_buffer_min1` saw 5 hits instead of 4: the scenario
  read the events after `end_exact`, while players kept ticking in real
  time (harness use bug; now read before leaving exact mode).
  `spawn_*` failed because my expectation (joiner placed inside the border)
  was wrong: `PrepareSpawnTask` uses the raw spawn (see traps); rewritten
  from source as `spawn_packet_follows_border_placement_does_not`. Run 2:
  15/16 (the unrelated `combat::edge_death_respawn::stock_respawn_packet_order_vanilla`
  matched the filter and passed); `damage_exactly_at_buffer_none` tripped
  `INFRA: catch-up tick`, passed rerun alone.
- Sleep (19): run 1, 0/19: console `setblock` before any join ("That
  position is not loaded"); the bed fixture now runs after the first join.
  Run 2: 16/19. `skip_resets_rain` / `skip_keeps_rain_without_weather_cycle`
  failed because 100 ramp ticks end at 0.99999934F, not 1.0 (fixture now
  ramps 110 ticks; trap recorded); `skip_exactly_on_tick_101` tripped
  `INFRA`. Run 3 (alone, `--test-threads=1`): `skip_exactly_on_tick_101`
  and `skip_keeps_rain_without_weather_cycle` passed,
  `skip_resets_rain` tripped `INFRA`; rerun: passed (a further rerun hit
  `INFRA` again: the exact-tick driver is sensitive to host load, never
  a vanilla verdict).

Mutation evidence: the SmolMC failures above (one-clock full sync with
rate 0, instant skip) are concrete wrong values the tests reject; the
stock failures of run 1 show the assertions also reject off-by-one
cadence (5 vs 4 hits) and wrong placement.
