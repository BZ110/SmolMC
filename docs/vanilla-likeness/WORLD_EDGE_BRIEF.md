# World edge-case expansion brief (read fully)

This brief adapts [COMBAT_EDGE_BRIEF.md](COMBAT_EDGE_BRIEF.md) to the
**World** category. Read that file first, including its WAVE 2 ADDENDUM.
Every rule in it applies here: expectations only from `unz/`, no weakening,
bounded waits, no production or shared-harness edits, isolated copies,
mandatory stock witnesses. The substitutions below replace its combat-specific
parts.

## Area and file layout

- Module directory: `crates/sessions/src/vanilla_likeness/world/` (not
  `combat/`). New files go in `world/<PREFIX>_*.rs`. Register them in the
  COPY's `world/mod.rs` after the existing lines. The suite owner adds them in
  main.
- Area doc: `docs/vanilla-likeness/areas/world-<PREFIX>.md`. Use the same
  sections as the combat slice docs: coverage table, defects table with IDs
  `WLD-<PREFIX>-NN`, traps found while tracing, open questions, not covered
  with reasons, stock witness results, and STATUS.
- Run your slice:
  `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::<PREFIX> -- --test-threads=4`.
  Run stock witnesses with
  `VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored --test-threads=2`.
- Copy back only `world/<PREFIX>_*.rs` and your doc (plus a
  `world-<PREFIX>-harness.patch` if you truly need a shared-harness change).

## What "World" means here

World is the Play-state server around the player, apart from combat.
Connection lifecycle and validation, movement, teleports, chunk and light
streaming, entity tracking, time, weather, world border, gamerules,
commands and permissions, persistence, world generation, dimensions, and the
multiplayer social surface (player list, chat, teams, scoreboard). Pre-Play
login and configuration belong to the Protocol category, so stay out of
them. Combat is complete; do not duplicate `combat/`.

## Existing World coverage (deduplicate first)

`world/` already has 26 modules and 423 executed cases. Before writing
anything, grep them, plus `protocol/`, `survival/` and `entities/` for your
topic:
`grep -rn "async fn \|fn " crates/sessions/src/vanilla_likeness/world/`.
The stale summary in `docs/vanilla-likeness/areas/world.md` lists defects
WLD-01–15. Add only what is not already asserted. Prefer boundary pairs,
every variant of every enumerated option, ordering between mechanics, and
negative cases.

## Useful facts already established

- The stock harness is reliable again. Port leases give a fresh world per
  server, and a foreign-server check fails as `ENV:` instead of corrupting a
  precondition. Nether and End chunks decode with the correct section count.
  The `minecraft:vibration` particle decodes.
- `tick freeze` does not freeze players on stock. Use the exact-tick driver
  in `combat/pvp_support.rs` (and the wrappers in
  `combat/edge_proj_support.rs`) for exact player-tick assertions.
- On stock, `/summon` and `/tp` centre whole-number x/z coordinates
  (`WorldCoordinates`). A `/gamerule` set to its current value fails. A
  console `fill` before any player joins gets no reply. A player teleported
  into open air is kicked after 80 ticks (`clientIsFloating`).
- SmolMC's world dimension key is `smolmc:bootstrap`. A test that needs the
  vanilla key asserts the vanilla value and records the defect; it never
  adapts.
