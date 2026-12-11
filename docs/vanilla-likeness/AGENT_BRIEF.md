# Brief for vanilla-likeness area authors (read fully)

Repo: $REPO_ROOT (SmolMC, Rust Minecraft 26.3 / protocol 777 server). Other agents edit it concurrently; never disturb them.

## Ground rules (non-negotiable)
- Expected values ONLY from decompiled vanilla 26.3 at $REPO_ROOT/unz/net/minecraft (read-only; server+common code, no client package) and $REPO_ROOT/unz/data/minecraft. Never from SmolMC code/tests/docs, wikis or memory. Cite paths. Trace execution paths across classes. If ambiguous after research, record an open question instead of guessing.
- You may read SmolMC code only to learn how to TRIGGER a mechanic, never to choose expected values.
- Never weaken assertions, add conditional passes, #[ignore]/skip failing tests, loosen tolerances, or change an existing test's vanilla expectation to match SmolMC. Do not fix SmolMC. Failures are defect reports.
- Read: docs/vanilla-likeness/{README.md,AUTHORING.md}, crates/sessions/src/vanilla_likeness/harness/{mod.rs,packets.rs,codec.rs}, vanilla.rs, protocol/join.rs (exemplar), combat/ + docs/vanilla-likeness/areas/combat.md (exemplar area + doc; note its "traps found while tracing").
- Bounded execution: every wait must be bounded. Use server.until(&c, max_ticks, "what", pred) / server.tick(n); never loops without a bound. NEVER hold a `client.st()` guard while calling any other helper that reads client state (events_since, mark, entity, position, st, ctx closures, view...): read into locals first. The harness panics with HARNESS DEADLOCK GUARD on re-entrance.

## Isolation workflow (mandatory)
1. `cd $REPO_ROOT && scripts/vanilla_likeness/isolated_copy.sh <AREA>` → ${VL_WORK_DIR:-/tmp/vl-work}/<AREA> (refreshes it from the main tree). Work ONLY there. Never run cargo in the main repo.
2. Test: `cd ${VL_WORK_DIR:-/tmp/vl-work}/<AREA> && eval "$(scripts/vanilla_likeness/isolated_copy.sh --env)" && scripts/vanilla_likeness/test.sh vanilla_likeness::<AREA>:: -q 2>&1 | tail -40` (runs with optimized terrain deps; ~50 ms setup per test). Only run your area, not the full suite.
3. Code only in crates/sessions/src/vanilla_likeness/<AREA>/. For a NEW area add `mod <AREA>;` to the copy's vanilla_likeness/mod.rs (copy only; the suite owner adds it in main). No shared harness edits; put helpers/decoders in your area (decode Event.raw of Cb::Other with harness::codec::Rd, citing the vanilla codec). If a harness bug truly blocks you, patch your copy and save the diff as docs/vanilla-likeness/areas/<AREA>-harness.patch.
4. Doc docs/vanilla-likeness/areas/<AREA>.md per areas/TEMPLATE.md and the combat.md exemplar: coverage table, defects table (classes DISCREPANCY/MISSING/POLICY/INFRA/ENV/CONCURRENT/INVESTIGATE; vanilla expectation + source path; observed; repro command), open questions, not-yet-covered, negative/mutation validation evidence (mutations only in your copy, reverted).
5. Copy back ONLY: `rsync -a ${VL_WORK_DIR:-/tmp/vl-work}/<AREA>/crates/sessions/src/vanilla_likeness/<AREA>/ $REPO_ROOT/crates/sessions/src/vanilla_likeness/<AREA>/`, the doc, optional patch, and scripts/vanilla_likeness/<AREA>_*.py. Nothing else.
6. Final answer: test count, pass/fail, defect summary, open questions, harness issues, paths copied back.
