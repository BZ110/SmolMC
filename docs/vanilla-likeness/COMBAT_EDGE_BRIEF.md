# Combat edge-case expansion brief (read fully)

Repo: $REPO_ROOT (SmolMC: Rust Minecraft 26.3 / protocol 777 server).
Goal: EXPAND the vanilla-likeness combat test suite so that every edge case of
your slice, as defined by decompiled vanilla 26.3 in `unz/`, has a test. You are
writing TESTS, not fixing SmolMC. Failing tests are defect reports and are the
expected outcome for many cases.

## Mandatory reading before writing anything
- docs/vanilla-likeness/AGENT_BRIEF.md (rules + isolation workflow) and
  docs/vanilla-likeness/AUTHORING.md (doc-block contract, assertion rules,
  failure classes). These rules are non-negotiable.
- docs/vanilla-likeness/areas/combat.md (exemplar + "traps found while tracing").
  Reuse those traps; several change expected values.
- crates/sessions/src/vanilla_likeness/harness/{mod.rs,packets.rs,codec.rs,backend.rs},
  crates/sessions/src/vanilla_likeness/vanilla.rs,
  crates/sessions/src/vanilla_likeness/combat/{mod.rs,formulas.rs,pvp_support.rs}
  (shared setup: `fight_with`, `duel`, geometry consts, decoders, bit-faithful
  formula ports). Reuse these helpers; do not duplicate them.

## Ground rules (summary; the briefs above win on any conflict)
- Expected values ONLY from `unz/net/minecraft/**` and `unz/data/minecraft/**`
  (read-only). Cite real paths + method names. Trace across classes. Never take
  expectations from SmolMC code/tests/docs, wikis or memory. You may read SmolMC
  code only to learn how to TRIGGER a mechanic.
- Exact values where vanilla is deterministic; floats only with the error vanilla
  itself introduces (state it in WHY). Randomness: assert only ranges/invariants
  vanilla guarantees for every seed.
- No conditional passes, no #[ignore] for failing SmolMC cases, never weaken or
  edit existing tests' expectations. If you believe an existing test is wrong,
  prove it from unz and record it as an open question in your doc section.
- Every wait is tick-bounded (`server.until`, `server.tick`). Never hold a
  `client.st()` guard while calling another helper that reads client state.
- Fixtures set preconditions only. A fixture that panics with MISSING
  FUNCTIONALITY (unrepresentable item, no operator grant, unsupported game mode,
  unsupported effect/mob) is a valid failure: still write the test, with the full
  vanilla assertion after the fixture, so it becomes meaningful when SmolMC grows.
- Do NOT edit SmolMC production code. Do NOT edit shared harness files or
  existing combat test files. Do NOT run cargo in the main checkout.

## Avoid duplicates
First inventory what already exists for your slice:
`grep -rn "async fn " crates/sessions/src/vanilla_likeness/combat/ | grep -i <term>`
(also check entities/ and survival/ for projectile/effect/environment overlap).
Only add cases that are NOT already asserted. Prefer boundary pairs (just below /
at / just above every threshold), every level of every enchantment/effect,
every material/weapon class, ordering/interaction cases between mechanics, and
negative cases (the mechanic must NOT fire).

## Isolation workflow
1. `cd $REPO_ROOT && scripts/vanilla_likeness/isolated_copy.sh <COPY>`
   (COPY is given in your slice) -> ${VL_WORK_DIR:-/tmp/vl-work}/<COPY>. Work only there.
   To save build time you may first clone the main target dir:
   `cp -cR $REPO_ROOT/target/vanilla-likeness-opt ${VL_WORK_DIR:-/tmp/vl-work}/<COPY>/target 2>/dev/null || true`
   (APFS clone, instant).
2. Env: `cd ${VL_WORK_DIR:-/tmp/vl-work}/<COPY> && eval "$($REPO_ROOT/scripts/vanilla_likeness/isolated_copy.sh --env)"`
   (run the MAIN checkout's script so CARGO_HOME/RUSTUP_HOME resolve; it sets
   CARGO_TARGET_DIR=$PWD/target). Then
   `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<your_prefix> -q 2>&1 | tail -60`
   Run long commands with run_in_background and wait for the notification.
3. New code only in NEW files `crates/sessions/src/vanilla_likeness/combat/<PREFIX>_*.rs`
   (PREFIX given in your slice). Register them in the COPY's `combat/mod.rs`
   with `mod <file>;` lines (copy only; the suite owner adds them in main).
   Put any decoders/helpers you need in your own files, citing the vanilla codec.
4. Stock oracle (strongly recommended for non-trivial expectations): the
   dual-backend runner `harness::backend::Backend` runs the same scenario
   against unmodified vanilla 26.3 (see combat/pvp_ammo.rs and pvp_support.rs
   for the pattern: one SmolMC #[tokio::test] and one
   `#[ignore = "requires stock vanilla 26.3"]` stock witness per scenario).
   Run stock witnesses with
   `VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored --test-threads=2`
   (other agents run stock servers too; never more than 2 threads). A stock
   failure means YOUR expectation or harness use is wrong: fix the test, never
   accept it. If stock is unavailable or too slow for a case, say so.
5. Write your doc section to `docs/vanilla-likeness/areas/combat-<PREFIX>.md`
   in the COPY: coverage table (mechanic, vanilla source, tests, boundaries),
   defects table (ID `CMB-<PREFIX>-NN`, class, tests, vanilla expectation +
   source, observed SmolMC value, repro filter), open questions, not-yet-covered
   (with the reason), stock witness results.
6. Copy back ONLY your new files:
   `rsync -a ${VL_WORK_DIR:-/tmp/vl-work}/<COPY>/crates/sessions/src/vanilla_likeness/combat/<PREFIX>_*.rs $REPO_ROOT/crates/sessions/src/vanilla_likeness/combat/`
   and the doc to `$REPO_ROOT/docs/vanilla-likeness/areas/`.
   Do not touch main's combat/mod.rs.

## Final answer (concise; this is all the suite owner sees)
- Files copied back + the exact `mod` lines to add to combat/mod.rs.
- Counts: SmolMC tests added (pass/fail), stock witnesses added (pass/fail/not run).
- Defect summary (one line per defect group with first-failure class).
- Open questions; anything you could not cover and why.
- Confirm the full compile of the combat shard succeeded in your copy and that
  you edited no shared/existing file.

## WAVE 2 ADDENDUM (read this too)
- Wave 1 already added `combat/edge_{melee,enchant,defense,death,mobs,proj,effects}_*.rs`
  with docs `docs/vanilla-likeness/areas/combat-edge_*.md`. Read the doc(s)
  relevant to your slice FIRST, including their "traps", "open questions"
  and "not yet covered" sections. Your job is to close those gaps. Reuse
  their support modules (e.g. `edge_melee_support::dual_cases!`,
  `edge_mobs_support::dual!`, `edge_proj_support` exact-tick wrappers,
  `edge_effects_support::{fight_ctl,duel_ctl,lone}`, `edge_death_common`)
  instead of copying them. Register your new modules in the copy's mod.rs
  AFTER the existing edge_* lines.
- Settled by stock witnesses in wave 1: a resting server player's motion is
  (0, -0.08*0.98F, 0) = (0, -0.0784000015258789, 0) because server players
  run travel physics; knockback/impulse expectations must start from it.
  `fixture_effect` needs `enable_control` before the first join (see
  edge_effects_support). `fixture_vitals` sends no SetHealth (known INFRA).
- The shared harness now decodes item components `weapon`,
  `blocks_attacks`, `damage_resistant`, `death_protection`
  (`harness/packets.rs`: Component::{Weapon,BlocksAttacks,DamageResistant,
  DeathProtection}). Stock `/give` with these components is therefore usable.
- "Not coverable" is acceptable ONLY for: outcomes that depend on an RNG
  roll vanilla does not bound usefully, or behaviour with no protocol-
  visible effect. Everything else that stock vanilla can set up (operator
  commands, /summon with NBT, /ride, /weather, /effect ... true, /give with
  components, /gamerule, /difficulty, /setblock, /fill) MUST get a test;
  SmolMC failing at the operator gate is fine.
- Stock contention: other agents run stock servers concurrently. Use
  `--test-threads=2` (1 for long exact-tick witnesses). An `INFRA: catch-up
  tick` guard trip is environmental: rerun that witness alone; never weaken it.
