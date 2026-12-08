# Stock 26.3 reference environment and differential testing

Status at 2026-12-06 23:00 (America/Toronto): **imported and live-verified
against unmodified vanilla 26.3 on macOS arm64 (OpenJDK 25.0.5).**
All 5 `protocol::stock_reference` tests and the stand-in dry run pass.
Everything below is Awaiting validation.

## Purpose

The suite's expected values come from decompiled vanilla in `unz/`. The stock
backend runs the unmodified 26.3 dedicated server and connects the same
harness `Client` to it, so a scenario's expectation can be checked against
stock behavior, independently of SmolMC. A failure on the stock backend means
the expectation or the stock harness is wrong, never SmolMC.

## Components

| Path | What | State |
|---|---|---|
| `.tools/jdk25/` | Temurin `OpenJDK25U-jdk_x64_linux_hotspot_25.0.5.1_2.tar.gz` plus its `.sha256.txt`; `SOURCE.md` gives provenance. Linux x64 only. On macOS, `reference_server.py`, `dry_run.sh`, and `harness::stock::unavailable()` auto-detect native JDK 25 (`/usr/libexec/java_home -v 25` or Homebrew `openjdk@25`, or `VL_JAVA`). git-ignored. | Verified on macOS arm64 (OpenJDK 25.0.5); Linux tarball sha256 verified. |
| `scripts/vanilla_likeness/reference_import.sh` | Run on the Mac. Copies `versions/26.3/26.3.json`, `26.3.jar` and every library artifact from the launcher dir (`MC_DIR`, default `~/Library/Application Support/minecraft`) into `.tools/mc-26.3/`, then writes `SHA256SUMS`. | **Executed**: copied 82 files into `.tools/mc-26.3/`; only non-macOS native jars skipped. |
| `scripts/vanilla_likeness/reference_server.py` | Selects JDK 25 (macOS native / `VL_JAVA` / Linux `.tools/jdk25` unpack), writes an isolated server dir `target/vl-reference/<profile>-<port>` (eula, `server.properties` including `white-list=false`), builds the classpath from the 26.3 JSON, launches `net.minecraft.server.Main --nogui`, and runs `setworldspawn 0 64 0` (smolmc-flat) and `gamerule respawn_radius 0`. Modes: `smoke`, `serve` (console on stdin; `stop` ends). `VL_REFERENCE_ROOT` overrides the repository root. | **Verified**: stand-in dry run passed (6.05 s total, 2.33 s Rust test); real 26.3 `smoke` passed (0.267 s startup, zero generator warnings). |
| `scripts/vanilla_likeness/standin/Main.java`, `dry_run.sh` | A **stand-in** `net.minecraft.server.Main` (NOT vanilla, no game protocol) that answers the console commands the tooling uses with the en_us texts. `dry_run.sh` builds a throwaway root and runs the Python smoke and the Rust console self-test. | **Passed** in 6.05 s (Rust test 2.33 s; 60 s shutdown stall resolved). |
| `crates/sessions/src/vanilla_likeness/harness/stock.rs` | `Stock` backend: `start(profile)`, `command`, `run(cmd, expect)`, `game_time`, `freeze`, `step(n)`, `step_bulk(n)`, `quiet`, `join`, `op`, plus console fixture helpers (`setblock`, `fill`, `give`, `clear`, `tp`, `gamemode`, `summon`, `difficulty`, `time_set`), and `Drop` (sends `stop` and closes stdin). `Client::connect_stock` performs the real handshake and offline login, then shares `configure_client` and `pump` with the SmolMC backend. `unavailable()` checks `.tools/mc-26.3` and JDK 25. | **Verified**: 3 non-ignored self-tests + 1 stand-in test + 5 real 26.3 stock tests pass. |
| `harness/mod.rs` changes | The configuration loop was moved into `configure_client` (unchanged behavior). `Shared.fixed_tick` was added: `u64::MAX` keeps the virtual clock; otherwise `pump` stamps events with the stepped game time. | Verified in full suite run (`macos-full-current.log` and `macos-full-final.log`) and against live stock 26.3. |
| `protocol/stock_reference.rs` | Five `#[ignore]` stock differential tests: `stock_backend_joins_freezes_and_steps_exactly`, `stock_join_sequence_matches_protocol_join_expectations` (14 `protocol::join` assertions), `stock_redstone_timing_and_sound_exclusion_match_expectations` (lever, comparator, stone button 20 t, stone pressure plate 19 t delta, powered-rail 8-block propagation), `stock_actor_sounds_strengthened_contracts_and_snowball_match_expectations` (door/trapdoor/hoe SND-01, CMB-08 hurt sound, ITM-07 drop swing, ENT-08 0-damage snowball), and `stock_containers_fluids_and_fishing_match_expectations` (concurrent shared chest, water 5 t spread, fishing bobber grounded retrieval wear = 2). | **5/5 passed** against live unmodified vanilla 26.3 in 71.03 s. |

### server.properties overrides (everything else is vanilla default)

`online-mode=false`, `enforce-secure-profile=false` (no Mojang session),
`white-list=false` (`DedicatedServerProperties.java:174` defaults `white-list`
to `true` in 26.3, which otherwise rejects offline test clients),
`spawn-protection=0` (default 16 blocks non-op edits at spawn),
`max-tick-time=-1` (no watchdog while frozen), `pause-when-empty-seconds=0`,
`server-ip=127.0.0.1`, `level-type=minecraft:flat`, and for `smolmc-flat`
the layers air 124, bedrock 1, dirt 2, grass 1 (grass at y = 63).

**Source-verified (2026-12-06):** `FlatLevelGeneratorSettings.CODEC`
(`world/level/levelgen/flat/FlatLevelGeneratorSettings.java:39-49`),
`FlatLayerInfo.CODEC` (`FlatLayerInfo.java:13-17`), and
`FlatLevelSource.buildTerrain` (`FlatLevelSource.java:74-96`, layers start at
`min_y = -64`, so 128 layers place grass at `y = 63` and spawn at `y = 64`)
match `SMOLMC_FLAT` exactly. Confirmed at runtime against live 26.3 with zero
codec warnings.

### Live-stock findings (2026-12-06)

Running the differential suite against unmodified vanilla 26.3 immediately
caught three subtle behaviors:

1. **`LeverBlock.useWithoutItem` (`LeverBlock.java:71`)** calls
   `this.pull(stateBefore, level, pos, (Player) null)` on the server, so
   `block.lever.click` IS sent to the acting player as well as observers.
   Reverted the erroneous actor-exclusion in
   `blocks::redstone::lever_toggles_with_sound_and_strongly_powers_attached_block`
   (Candidate). All 9 other actor-sound call sites (`DoorBlock`, `TrapDoorBlock`,
   `ButtonBlock`, `ComparatorBlock`, `BlockTransformer`, `FlintAndSteelItem`,
   `Creeper`, `AbstractCow`) were re-checked in `unz/` and do pass `player`.
2. **`ServerPlayer.drop` (`ServerPlayer.java:2261-2263`)** calls
   `containerMenu.setRemoteSlot(...)`, suppressing `ContainerSlot` back to the
   predicting client. Reading the authoritative server slot after `DROP_ITEM`
   requires a stale-state inventory resync (`refresh`), as other tests in
   `items/hands.rs` do. Flagged for user authorization on the strengthened
   approved contract `items::hands::drop_does_not_swing_for_self`.
3. **`FishingHook.onGround()` dry-ground oscillation (`FishingHook.java:242-251`,
   `Entity.java:832-835`)**: on the tick the hook lands (`onGround = true`),
   it zeroes `deltaMovement`; on the next tick, `!onGround()` skips gravity
   and `move(Vec3.ZERO)` clears `onGround = false` (`isLocalInstanceAuthoritative`),
   then the following tick re-adds gravity and sets `onGround = true` again.
   `EntityTypes.FISHING_BOBBER` only syncs every 5 ticks (`updateInterval(5)`).
   In `Stock` (real-time server), call `stock.quiet().await` after sending the
   retrieve `use_item` so `pollTask()` executes `retrieve()` while frozen on
   the `onGround = true` tick before the next `step(1)` flips `onGround`.

### Time model

The stock server runs in real time. After `freeze()` (`tick freeze`, reply
"The game is frozen"), `step(n)` repeats the following n times:

1. Set `fixed_tick = t+1`.
2. Send `tick step 1` and wait for "Stepping 1 tick(s)".
3. Poll `time query gametime` until it reports t+1.
4. Wait 150 ms with no client packets.

Packets that arrive during a step are stamped with that step's game time.
Join before freezing if the join sequence must show `TickingState(20, false)`.

### Shutdown fix (verified 2026-12-06)

`Stock.stdin` (`Mutex<Option<ChildStdin>>`) closes stdin after sending `stop`
in `Drop`, and `reference_server.py serve` breaks on `stop`. Verified via
`scripts/vanilla_likeness/standin/dry_run.sh`: total runtime **6.05 s**
(Rust console test **2.33 s**, down from 62 s).

## Commands

```sh
scripts/vanilla_likeness/reference_import.sh                      # already run on Mac (.tools/mc-26.3/)
scripts/vanilla_likeness/standin/dry_run.sh                       # tooling dry run (6.05 s)
python3 scripts/vanilla_likeness/reference_server.py smoke        # real 26.3 server smoke (8 s)
CARGO_TARGET_DIR=target/vanilla-likeness-opt scripts/vanilla_likeness/test.sh \
  vanilla_likeness::protocol::stock_reference -- --ignored --test-threads=1
```

## Next steps for differential testing

1. Done: imported `.tools/mc-26.3/`, verified `FlatLevelGeneratorSettings.CODEC`
   and `white-list=false`, passed smoke + 5/5 `stock_reference` tests on live 26.3.
2. Done: added `Stock` console-fixture helpers (`setblock`, `fill`, `give`,
   `clear`, `tp`, `gamemode`, `summon`, `difficulty`, `time_set`, `step_bulk`)
   and ported redstone (lever, comparator, stone button, stone pressure plate,
   powered rail), actor sound exclusions (SND-01), strengthened CMB-08 / ITM-07,
   ENT-08 snowball, concurrent chest, water 5 t spread, and grounded fishing rod wear.
3. Next: port additional MISSING-only scenarios (hopper/dispenser, pistons,
   repeater lock, redstone torch burnout, villager/zombie conversion, sleep
   quorum, campfire, furnace XP) and consider a shared scenario abstraction so
   one body runs on both backends.
