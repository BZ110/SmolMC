# vanilla-likeness

A behavioural parity suite that checks SmolMC against vanilla Minecraft 26.3
(protocol 777). Vanilla defines correctness; the tests enforce it. A failing
test with a sourced expectation is a defect report, not a broken test.

- Authoring contract: [AUTHORING.md](AUTHORING.md)
- Coverage inventory: [COVERAGE.md](COVERAGE.md)
- Defect inventory: [DEFECTS.md](DEFECTS.md)
- Per-area detail: [areas/](areas/)

## Running

The suite is opt-in so that the default `cargo test --workspace` used by
other contributors is unaffected by its (expected) failures.

```sh
# everything
cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::
# one subsystem
cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::combat::
# one test, with output
cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::protocol::join::join_sends_held_slot_zero -- --nocapture
```

The recommended runner is `scripts/vanilla_likeness/test.sh [filter]`. It
uses its own target directory (`target/vanilla-likeness-opt`) and compiles
`smolmc-world` and `smolmc-chunks` at opt-level 2 for that run only, through
command-line `--config`. Debug assertions and overflow checks stay on, and
no workspace build setting changes. Per-test server start drops from about
1 s to about 50 ms. Plain `cargo test ... --features vanilla-likeness` gives
the same results, only slower.

Keep the libtest log and pass it to the failure indexer. A completed run
with parity failures exits 101. The indexer checks that the number of
indexed panics matches the full libtest summary.

```sh
mkdir -p target/vl-recovered/logs
scripts/vanilla_likeness/test.sh vanilla_likeness:: -q > target/vl-recovered/logs/full.log 2>&1
python3 scripts/vanilla_likeness/index_failures.py target/vl-recovered/logs/full.log target/vl-recovered/logs/failures.tsv
```

Compact diagnostics show decoded packets and raw payload lengths. Tests
can still read the original `Event.raw` when inspecting undecoded fields.

### Shared immutable terrain

`harness::cached_base` generates each preset's base terrain once per test
process and shares the `Arc<ImportedTerrain>`. Generation is a pure function
with no RNG or clock, and the value is only shared after its last mutation
(`relight_base`). Edits go to each instance's copy-on-write overlay, the
same way production shares one base across instances. Everything mutable is
built per test: the `Service`, worlds, overlays, sessions, replication,
entity IDs and metrics. Two self-tests enforce this.
`harness_cached_base_is_byte_identical_to_fresh_generation` compares the
cached base's encoded chunk packets with a fresh generation for every preset.
`harness_cached_base_isolates_edits_between_servers` checks that one
server's edit reaches neither the shared base nor another server.

The encoded chunk templates (`ImportedChunks`) are still built per test
inside `Service::new_terrain`. Sharing them would need a production
constructor change, so the suite does not do it. The opt-level runner makes
their cost small.

## Architecture

```
crates/sessions/src/vanilla_likeness/
  mod.rs               module index (one `mod` line per area)
  generated/ids.rs     vanilla IDs: packets, registries, block states (generated)
  vanilla.rs           name/ID lookups and shared vanilla constants
  harness/             in-process server + independent client
    codec.rs           wire primitives written from vanilla codecs
    packets.rs         typed clientbound decoders, serverbound encoders
    mod.rs             Server, Client, deterministic clock, fixtures
  harness_selftest.rs  checks on the harness itself (not parity tests)
  reference/           vanilla formula ports shared across areas
  <area>/              tests for one subsystem
scripts/vanilla_likeness/
  run_datagen.sh       runs the installed vanilla 26.3 data generator
  derive.py            reduces reports to generated/ids.rs (verifies every
                       block-state ID formula against blocks.json)
```

### Why in-crate

The real login path requires a Mojang-verified account. The suite runs
inside `smolmc-sessions` (behind `#[cfg(feature = "vanilla-likeness")]`) so
the harness can call the real post-authentication path of `Service::handle`
(`configure`, Play Login, `play`) with a synthetic profile, as the existing
private probes do. Everything after authentication is the production code.

### Determinism

The tokio clock is paused and kept from auto-advancing by a held blocking
task. Virtual time moves only through `Server::tick(n)` (50 ms per tick).
`Server::settle` waits in real time until loopback traffic is quiet while
virtual time stays frozen, so packet tick stamps are exact and repeatable
(verified: identical tick-stamped join streams across repeated runs).

### Independence from the implementation

The client decodes every packet with codecs written from the vanilla
`STREAM_CODEC`s, never with `smolmc_protocol_777`. Packet and registry IDs
come from the vanilla data generator. The only shared code is the transport
layer (`smolmc_network::transport` framing, compression, AES/CFB8), which
is not the behaviour under test.

### Configuration under test

`Spec::survival()`: generated flat terrain (bedrock y=60, dirt 61-62, grass
63), `build` world profile (survival game mode), crafting enabled,
`items-keep` inventory policy, PvP on. This is the most vanilla-like
configuration SmolMC offers.

### Bounded execution

Every wait in the suite has a bound, and hitting one fails the test with a
diagnostic instead of hanging.

| Wait | Bound | Failure message |
| --- | --- | --- |
| `server.until(...)` | `max` ticks (virtual) | `condition ... not reached within N ticks` + last events |
| `server.tick(n)` | `n` ticks | n/a |
| `server.settle()` | 30 s real time | `HARNESS TIMEOUT: server traffic never went quiet` |
| login/configuration reads | 30 s real time each | `HARNESS TIMEOUT: <phase>` |
| `ClientState` / game-state locks | immediate (`try_lock`) | `HARNESS DEADLOCK GUARD` |
| whole test (backstop) | 600 s real time (`VL_TEST_TIMEOUT_SECS`) | watchdog prints the test name and aborts |

On the current-thread runtime only the calling task can hold a
`ClientState` guard, so a busy lock always means re-entrance in the same
call chain (for example `format!("{:?} {}", c.st().x, k.events(m))`). With
`Mutex::lock` that deadlocks silently. With `lock_now` it panics at the
offending line. Read values into locals before calling other helpers.

Fixtures resolve every item before locking production game state, and
`with_game` closures run under `catch_unwind`. A MISSING FUNCTIONALITY panic
therefore never poisons the server's mutex and never turns into a
production-code panic during session teardown.

## Harness API summary

| Call | Purpose |
| --- | --- |
| `Server::start(Spec::survival()).await` | start a server (must be in a `start_paused` test) |
| `server.join("Name").await` | connect, configure, load; returns `Client` |
| `server.connect("Name", auto).await` | finish configuration before optional Play acknowledgment or load checks |
| `server.tick(n).await` | advance exactly `n` ticks |
| `server.until(&c, max, "what", pred).await` | tick until predicate; returns ticks taken |
| `server.now()` | ticks since start |
| `client.send(bytes)` / `send_all` | send serverbound packets (`harness::packets::out::*`) |
| `client.move_to(pos, on_ground)` | send a position packet |
| `client.st()` | locked `ClientState`: events, inventory, entities, blocks, health, effects... |
| `client.mark()` / `events_since(m)` | slice of the event log |
| `client.assert_healthy()` | no decode errors, no unexpected disconnect |
| `server.fixture_inventory(&c, &[(slot, "item", n)])` | replace inventory (menu slot numbering) |
| `server.fixture_block(pos, "block", &[props])` | set a block |
| `server.fixture_vitals(&c, hp, food, sat, exh)` | set health/hunger |
| `server.fixture_mob("cow", pos)` | spawn a mob, returns entity ID |
| `server.fixture_effect(&c, "speed", amp, ticks)` | apply an effect |
| `server.fixture_time(ticks, paused)` | set day time |
| `server.fixture_game_mode(&c, mode)` | set game mode |
| `vanilla::item_id`, `state`, `entity_type`, `sound`, `particle`, `mob_effect`, `menu` | vanilla IDs by name |

## Status

Validation status is tracked per module and slice in
[VALIDATION.md](VALIDATION.md) and the per-area reports under [areas/](areas/).
Newly authored tests begin as **Awaiting validation** until they pass four
separate gates: source-grounded **automated non-author review** (fresh AI
validation session, not independent human review), SmolMC execution, unmodified
stock 26.3 differential witnesses where stock-reachable, and isolated mutation
checks. See [COVERAGE.md](COVERAGE.md) for coverage scope,
[DEFECTS.md](DEFECTS.md) for tracked discrepancies, and
[test-status/README.md](test-status/README.md) for published pass-rate
snapshots.
