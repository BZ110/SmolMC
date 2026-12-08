# Authoring vanilla-likeness tests

This is the contract for every test in `crates/sessions/src/vanilla_likeness/`.
It applies to people and agents equally.

## 1. Where expected values come from

- Only from the decompiled vanilla 26.3 sources in `/unz` (workspace `unz/`)
  and from the vanilla data generator reports of the same build
  (`scripts/vanilla_likeness/run_datagen.sh`, reduced by `derive.py` into
  `generated/ids.rs`).
- Never from SmolMC code, its existing tests, its docs, community wikis or
  memory. If you remember a value, find it in `/unz` before using it.
- `/unz` contains the server-side and common code. It has no
  `net/minecraft/client` package. Client-side behaviour (rendering,
  prediction, the client's own packet replies) cannot be verified from it;
  do not assert client-only behaviour, and model required client replies
  only from what the vanilla *server* demands.
- When the source is ambiguous, keep reading. If it stays ambiguous, do not
  write a test that guesses: record the question under "Open questions" in
  the area document.

## 2. Documentation block (required)

Each test, or a tightly related group sharing one block, carries a doc
comment with these parts. Use real paths relative to `unz/net/minecraft/`.

```rust
/// VANILLA: world/entity/item/ItemEntity.java `tick`: age increments once per
///   tick; `age >= 6000` discards the entity (LIFETIME = 6000).
/// PATH: ServerLevel.tick → entityTickList → ItemEntity.tick
/// EXPECT: RemoveEntities for the item exactly 6000 ticks after it spawned.
/// WHY: 6000 = ItemEntity.LIFETIME; age starts at 0 when spawned.
/// DETECTS: early/late despawn, despawn by wall-clock drift, never despawning.
/// LIMITS: assumes the item is not picked up and not merged.
```

`VANILLA`, `EXPECT` and `DETECTS` are mandatory. Add `PATH`, `WHY` and
`LIMITS` whenever they are not obvious from `VANILLA`.

## 3. Assertion rules

- Exact values whenever vanilla is deterministic. Ticks are exact: the
  harness clock is virtual and every received packet carries the tick it
  arrived at.
- Floating point: allow only the error vanilla itself introduces on the wire
  (e.g. LpVec3 quantisation `scale/32766`, 1/4096 move deltas, float vs
  double). State the tolerance and why in `WHY`.
- Randomness: assert ranges or distributions vanilla guarantees (e.g. pitch
  in `[0.8, 1.2)`), or invariants that hold for every seed. Never assert a
  single RNG outcome you cannot derive.
- No conditional passes. Never write `if feature_missing { return }`, never
  accept two outcomes "to be safe", never `#[ignore]` a test because it fails.
- Do not weaken an established test. If you believe one is wrong, prove it
  from `/unz` and record the evidence in the area document; do not edit it
  silently.
- Failure messages must say what vanilla expects and what arrived. Use
  `harness::fmt_events` for packet context.
- End stateful tests with `client.assert_healthy()` so decode errors and
  unexpected disconnects fail the test.
- One behaviour per test where practical. A table-driven test is acceptable
  when each row is reported individually in the failure message.

## 4. Harness rules

- Tests are `#[tokio::test(start_paused = true)]` and use
  `harness::Server`/`Client` only. Advance time with `server.tick(n)`;
  never sleep.
- Fixtures (`fixture_inventory`, `fixture_block`, `fixture_vitals`,
  `fixture_mob`, `fixture_effect`, `fixture_time`, `fixture_game_mode`,
  `with_game`) set up preconditions. They must never stand in for the
  behaviour under test. A fixture that panics with `MISSING FUNCTIONALITY`
  is a valid failure.
- Do not mock, stub or bypass the code path under test.
- Do not call SmolMC gameplay functions to compute expectations.
- If you need a decoder or encoder the harness lacks, add it inside your area
  module (e.g. `combat/wire.rs`) from the vanilla codec, with a citation.
  Shared harness changes go through the suite owner.

## 5. Status vocabulary

- **Awaiting validation**: authored, self-reviewed, not yet independently
  audited. This is the status of every new test.
- **Approved contract**: independently audited and accepted. Only an
  explicitly authorised feature change may alter it.
- Never describe your own review as independent approval.

## 6. Classifying failures (area document "Defects" table)

| Class | Meaning |
| --- | --- |
| `DISCREPANCY` | Implemented, but behaves differently from vanilla. |
| `MISSING` | Vanilla behaviour absent (no packet, unsupported item/block/mob, fixture panic). |
| `POLICY` | Deliberate product choice that differs from vanilla (e.g. starter kit); needs a product decision, still a vanilla discrepancy. |
| `INFRA` | Harness or decoder problem. Fix the harness, not the expectation. |
| `ENV` | Nondeterministic or environment-dependent failure. |
| `CONCURRENT` | Blocked by in-progress work of another agent (compile error, moving API). |
| `INVESTIGATE` | Expectation needs more source research. |

Each defect row: ID, class, test name(s), vanilla expectation with source
path, observed behaviour, minimal reproduction (the test command).

## 7. Mutation / negative validation

Where practical, show the test detects incorrect behaviour: run it against a
deliberately broken copy of the implementation in an isolated directory
(never the shared working tree), or show that the currently observed wrong
value fails it. Record the evidence in the area document.
