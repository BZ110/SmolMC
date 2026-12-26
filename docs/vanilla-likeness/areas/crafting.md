# Crafting and smelting

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::crafting::`.
The inherited full run had 2,510 tests, 111 passes and 2,399 failures.

**Current status (2026-12-25): 2,620 passed / 0 failed** against production
(`cargo test -p smolmc-sessions --features vanilla-likeness --lib --
vanilla_likeness::crafting:: --test-threads=8`, /tmp/crf_run7.txt). The
campaign that closed the family: W1 full recipe DB + matching engine
(`crafting_prod_derive.py` -> `crafting_db.rs`, commit 68f86fe); W2 furnace
green (`used` recipes + XP orbs, viewer counters, menu close on entry
removal); W3 brewing 63/63 (`brewing.rs`); W4 dye + campfire; special-recipe
cluster (repair/imbue/firework/banner/shield/book-cloning); furnace/menus
clusters (close-drops via `drain_crafting`, CLONE in window-0 dispatch);
book/wire cluster (per-player `BookState`, LIMITED_CRAFTING gate in
`result_gated`, `/recipe give|take`, pickup/craft unlocks, sb 0x2f/0x30
handlers, per-entry ADD flags, V12 `SMOLWS12` persistence of
known/highlighted/settings).

Mutation evidence (manual procedure; the snapshot tool does not see
main-checkout edits): seven mutants killed — `result_gated` bypass
(target `book::limited_crafting_blocks_locked_recipe_until_awarded`,
message `limited_crafting=true must block un-unlocked oak_planks`),
`BookState::seen` no-op (`wire::recipe_book_seen_recipe_clears_highlight...`,
`FLAG_HIGHLIGHT (2) cleared (flags=2)`), PlaceRecipe known-check removal
(`wire::place_recipe_wire_packet_checks_unlock...`, `must ignore locked
recipe`), pickup-unlock removal (`book::item_pickup_unlocks...`), V12
attach-restore removal (`book::recipe_book_change_settings_persists...`,
`must persist across save/restart`), `revoke` no-op
(`book::recipe_take_revokes...`, `expected RECIPE_BOOK_REMOVE`), and
`book_add` replace=true (`book::item_pickup_unlocks...`, `expected
RECIPE_BOOK_ADD (replace=false)`). Each run paired with a passing companion
control; all reverted.

Automated review cycle (fresh non-author validator sessions, not independent
human review): round 1 REQUEST-CHANGES — two majors fixed: `book_initial`
now sends known-only (`ServerRecipeBook.sendInitialRecipeBook` iterates
`known`; full-list ADD would resurrect revoked recipes on rejoin) and the
ADD flags are per-entry `showNotification()` (`ServerRecipeBook.addRecipes`
`:76`; only `crafting_table.json` sets `show_notification: false` -> flags
2, all others 3); pickup unlock now guarded `got > 0`. Finding 5
(shift-click gate bypass) cleared by source: `PersonalSlots::slot(0)` is
`None` and `apply_drag` requires `slot().is_some()`, so the drag path
cannot take the result; result taking is exclusively the gated
`take_output`. V12+V11 dual-feature probe added
(`item_section.rs::v12_round_trip_furnace_extension_and_recipe_book`).
Remaining LIMITS: `place_recipe` inventory-full clear does not drop to the
world (vanilla `placeItemBackInInventory` drops; Grid::place_recipe has no
entity-spawn access) and `/recipe` feedback counts requested ids rather
than the `awardRecipes` return. Post-correction family re-run: 2,620/0
(/tmp/crf_run8.txt).

Harness fidelity fix: `serve_post_login` builds `LoginRules` from the routed
world's `GameRules` (mirroring `Service::handle`) instead of
`..Default::default()` — the Login `limited_crafting` flag previously never
reflected the rule on the test join path.

LIMITS (documented, not defects): `recipesUsed` is a fixed 8-slot accumulator
on `Snapshot`, not persisted; fractional `createExperience` +1 chance not
modelled (floor only); `/recipe` keys match book displays by output item id
(no recipe resource-key registry) and feedback counts the requested ids
rather than the `awardRecipes` return; `map_cloning` not generated;
`place_recipe`'s inventory-full clear returns the ghost mid-loop without
committing the cleared grid or dropping to the world (no entity-spawn access
in `Grid::place_recipe`; vanilla drops via `placeItemBackInInventory`);
close-drops use the 2 s pickup delay like
`player.drop` (40 ticks).

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Inventory/table recipes | `CraftingInput.ofPositioned`, `ShapedRecipePattern.matches`, `ShapelessRecipe.matches`, `TransmuteRecipe`, `ResultSlot` and `data/minecraft/recipe/` | 2,009 generated recipe cases, representatives for tagged inputs, crafted count and input/remainder behavior |
| Furnaces | `AbstractFurnaceBlockEntity`, `AbstractFurnaceMenu`, `FurnaceFuelSlot` and cooking recipes | 116 generated smelts plus generated fuels by furnace type. Timing, menu data, rejected stone fuel and invalid stick recipe |

## Defects

All four inherited defects are RESOLVED by the campaign above (family
2,620/0 green; the listed tests pass): CRF-01/02 with the W1 production
recipe DB + matching engine, CRF-03/04 with the W2 furnace implementation
(`serverTick` progress broadcast and `AbstractFurnaceMenu` ingredient-slot
acceptance).

| ID | Class | Vanilla expectation and source | Observed | Test under `crafting` |
| --- | --- | --- | --- | --- |
| CRF-01 | MISSING | Vanilla item registry and recipe data include the inputs and benches. | 1,211 inherited failures at the inventory fixture, including unsupported smoker or blast furnace, so the cooking behavior remains unobserved for those cases. | `generated_recipes::fuel_blast_furnace_time_lava_bucket` |
| CRF-02 | MISSING / INVESTIGATE | `CraftingMenu.slotChangedCraftingGrid` sends the first matching recipe result, if enabled. | Empty or different result on 1,033 inherited cases that reached a result assertion. Confirm representative inputs and recipe ordering per group. | `generated_recipes` failures at `crafting/kit.rs:326` |
| CRF-03 | DISCREPANCY / INVESTIGATE | `AbstractFurnaceBlockEntity.serverTick` assigns `litTotalTime` and `litTimeRemaining` on the first eligible cooking tick. The open menu's `ServerPlayer.tick` broadcasts changed slots. | 126 inherited fuel tests never observed nonzero duration within 10 ticks. Another 19 failed after duration appeared, and ten smelts diverged at the completion timing assertion. For the wait failures, separate rejected fuel from a stalled cook or absent data packet. | `generated_recipes::fuel_furnace_lava_bucket` |
| CRF-04 | DISCREPANCY | `AbstractFurnaceMenu` uses a normal ingredient `Slot`, while `serverTick` rejects an unmatched recipe without consuming fuel. | The invalid-stick case's authoritative resync found the ingredient slot empty. | `furnace::invalid_ingredient_keeps_valid_fuel_unspent` |

## Source and validation notes

The 10-tick fuel wait is a bound on observing a wire update, with prerequisites
of an accepted fuel, an accepted smeltable input and free result space.
`AbstractFurnaceBlockEntity.serverTick` lights and increments progress in the
same tick once these conditions hold. `ServerPlayer.tick` calls
`containerMenu.broadcastChanges`, so ten ordinary ticks are sufficient to
observe a nonzero duration in a ticking chunk. The runner currently predicts
slots locally for ordinary input clicks. Those predicted values by themselves
do not prove that the server accepted the ingredient or fuel. Use stale-state
input resync for follow-up classification. The two new furnace cases already
assert the authoritative resync.

`crafting_derive.py` reproduced its generated output byte-for-byte. It records
31 special recipe types, nine campfire recipes and the filled-map transmute as
outside this generated subset. Continue with recipe book updates, multi-user
furnaces, special recipes and components, XP and remainders, both positive and
negative placement, full outputs and interrupt/resume behavior.
