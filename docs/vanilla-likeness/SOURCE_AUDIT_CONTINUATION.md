# Continuation source audit — 2026-12-07

**Status: author-side adversarial source review, NOT independent approval.** No
independent reviewer/subagent capability was exposed in this environment. No
new or amended test is promoted to Approved contract. Live unmodified stock
execution independently checks observations against the implementation under
specification; it is not independent review of test integrity. Expectations
must come from matching `unz/` code or matching-version generated data, not
SmolMC, and stock differences must be investigated rather than used to weaken
an assertion. Historical independent approvals in VALIDATION.md remain intact.

## Reviewed source paths and observations

Paths below are relative to `unz/net/minecraft/`. Relevant code was read,
not inferred from SmolMC behavior or prior assistant summaries.

| Candidate module | Vanilla code inspected | Audit outcome and limitations |
|---|---|---|
| `items/drag_boundaries.rs` (36) | `world/inventory/AbstractContainerMenu.java:408–470,860–884` | Confirms add gate (`count > slots.size()`), full same-item slot counts, use of a copy of carried stack for each share, cap and remaining count, right one / left floor. All rows use count >= targets >= 2. Existing ordinary slots permit placement; no custom component or restricted-slot coverage. Three stock representatives are not all-row verification. |
| `items/pickup_boundaries.rs` (54) | `world/inventory/AbstractContainerMenu.java:617–641`, `world/inventory/Slot.java` | Confirms occupied clickable gate, signed direction rule (zero ascending, otherwise descending), partial-first two passes, capacity-limited safeTake. Exact arrays checked by separate arithmetic script. Full-cursor no-op rows are potentially insensitive to ignored click; positive rows separately exercise collection. A subsequent stronger per-packet observation is needed before approval. |
| `items/use_selection.rs` (18) | `server/network/ServerGamePacketListenerImpl.java:1721–1732`, `world/entity/player/Inventory.java` | Confirms valid selection range, no cancellation for same/offhand, invalid logs rather than disconnect. SmolMC EOF cases must not be presented as eight separately demonstrated active-use faults; later flags/equipment/release are masked. The source predicate is verified here; replication and metadata paths still require full audit. |
| `world/experience_boundaries.rs` (27) | `server/commands/ExperienceCommand.java`, `world/entity/player/Player.java:1487–1546`, `server/level/ServerPlayer.java:601–625` | Confirms setter rejects >= needed, f32 borrow/carry, clamp of total, below-zero levels reset, query floor and piecewise threshold. Source total addition may overflow before clamp at extreme int values; current rows do NOT exercise this. All stock 27 observations reported in previous log; all SmolMC rows blocked by operator grant. |
| `world/invalid_motion_matrix.rs` (16) | `server/network/ServerGamePacketListenerImpl.java:445–456,1223–1236,2510–2517` | Confirms positions only NaN invalid, rotations must be finite, branch before position-budget/loaded gating. Earlier stock group timed out because the new candidate failed to call `freeze()`; console explicitly reported the game must be frozen. Added freeze in new candidate only, leaving all assertions unchanged. Stock rerun required. Potential further issue: `Text::plain` can lose structured translation keys; inspect actual disconnect response before any correction. |
| `items/clone_matrix.rs` (30 new) | `world/inventory/AbstractContainerMenu.java:591–595,225–239,331–358`; `world/inventory/Slot.java:127–131`; `world/entity/player/Player.java:1282–1284`; `world/level/GameType.java`; `world/item/Items.java`; `world/item/Item.java:448–456`; `core/component/DataComponents.java:483`; `server/network/ServerGamePacketListenerImpl.java:2247–2285`; `server/level/ServerPlayer.java:351–353` | CLONE ignores signed button, requires infinite materials and empty cursor, copies stack to its cap. Explicit game mode, exact inventory and empty cursor prerequisites. Requires fresh authoritative cursor/full-container response to reject a stale-model false pass, then checks entire inventory and cursor, health. Representative stock runs pending. |

## Review queue (not approved)

All earlier continuation modules remain Awaiting independent validation,
including air_effects, cake, scoreboard, axe/soil transformations, candle,
animal food, snow, statistics, cauldron, equipment, and note instrument
matrices. An independent reviewer should reconstruct expected rows from
`unz/`, not merely rerun the existing generator, and inspect the actual
fixture setup, packet codecs, observations and first-failure accounting.
Reviewers should prioritize candidate false passes, exact source semantics,
clock/packet ordering and negative controls. Source-review work is distinct
from live reference and isolated mutation results. No approved contracts
were changed by this audit.

## Additional direct row cross-checks

`scripts/vanilla_likeness/audit_inventory_rows.py` read 26.3 Java source and
checked all 54 pickup expectation tuples by a separately expressed two-pass
allocation model, all 36 drag row constraints and conservation, and all 34
clone rows including four stock representatives. It fails closed on changed
source expression shapes. `audit_generated_rows.py` compared generated row
sets directly with the source inputs (not generator regeneration): 96 axe
exact transformer/axis/sound rows; 255 candle tag/count/action rows; 36 animal
food tag/hand rows; 500 base note pitches, 24 head pitches, 20 covered cases;
360 positive equipment slot/hand/mode/comparison combinations and 106
restricted equipment hand-coverage rows. The last group does NOT establish
restricted-item eligibility; note enum membership and pitch coverage do NOT
independently establish the block-to-instrument mapping. Both scripts are
non-mutating and reproducible; JSON outputs and Java source hashes saved.

Further source read: `CakeBlock.java:89–106`, `FoodData.eat/add` and
`FoodConstants.saturationByModifier` confirm 2 food, 0.4 saturation, final
bite removal, full-food rejection and the candidate's positive hunger
control. Cake fixture remains blocked and stock counterpart absent.
`CandleBlock.java`, `FireChargeItem.useOn`, `FlintAndSteelItem.useOn` confirm
four-count bound, dry ignition, empty-hand extinction, state preservation,
item consumption/wear. **Current candle matrix does not assert sound or
particles**; earlier ledger wording about sound being masked was too broad.
Sound and waterlogging remain gaps. `Animal.mobInteract` and `setInLove`
confirm adult gate, one food consumption, inLove=600 and event 18, but full
subclass eligibility and metadata/fixture review remain outstanding.

## Batch 11 actual execution

- Main compilation succeeded using Rust 1.99.1 offline, locked; 9,047
  vanilla-likeness registrations, 9,173 whole crate tests.
- Clone 15 survival passes, 15 creative mismatches (empty authoritative
  cursor instead of expected max stack), four ignored stock in main filter.
  Four live stock representatives all passed separately. This is candidate
  evidence; not an independent review of all 30 cases.
- Invalid motion after adding missing freeze: 16/16 stock cases passed in
  one group (each exact reason and closure); 16 SmolMC cases fail at no
  disconnect within three ticks, so reason and closure assertions masked.
  Previous stock console timeout retained as setup defect, not gameplay.
- Isolated pickup mutation attempt #1: changed `inventory::pickup_all` helper
  (shared crafting/storage/furnace paths), but original and mutant window-0
  target/control both passed. This mutation did not exercise the actual
  production branch; **not a killed mutation or a demonstrated weak test**.
- Attempt #2: restored helper in isolated copy, changed only window-0
  `Inventory::transact` kind=6 gate to refuse cursor at cap-1. Original exact
  onefree and undercap tests both green; mutated target fails with cursor 63
  instead of 64 and source stack 2 instead of 1; mutated undercap control
  green. The main/isolated-build production hashes unchanged. Both attempts'
  patches, exact logs, build exits and source hashes preserved separately.
- Historical ledger refreshed from 64 complete named runs: 9,047 records,
  2,387 last-observed passes, 6,659 last-observed failures, 1 ignored-only.
  These are cross-build observations, NOT a current full-suite execution or
  a count of independently approved tests. Ledger regression tests 9/9.

No separate reviewer was available. No production changes or approved contract
changes made. Next work: independent review of pending source/fixture/assertion
contracts, explicit per-packet responses for no-op tests, container-specific
pickup-all to exercise shared helper, cake live counterpart and comparator,
waterlogged candle/light/sound, and other source gaps. Do not reuse the earlier
wrong-path mutation as negative-validation evidence.

## Batches 12–16: source and execution audit (2026-12-07)

- `FlowerPotBlock.useItemOn/useWithoutItem`, Blocks registrations: 37 stable
  mappings, 114 main blocked (44 item,70 state); 4 stock pass. Random
  eyeblossom transitions intentionally deferred. `audit_batch12_14.py`
  verifies mapping and row derivation, not independent reviewer approval.
- `AbstractContainerMenu.doClick PICKUP_ALL`, `CraftingMenu`, `Slot.safeTake`:
  45 table rows (18 pass,27 mismatch) and 10 result rows (6 pass,4 mismatch).
  Stock 6/6. Isolated shared `pickup_all` mutation removes second pass:
  exact original target/control pass, mutant target fails/control passes;
  main hash unchanged. Occupied gate positive followup masked in 3 cases;
  cursor check masked in descending failures. Arithmetic row audit is not
  a proof of the entire click contract.
- `DyeItem.interactLivingEntity`, `DyeColor`, `Sheep.shear`: 64 main dye cases
  reach exact color/cost but fail entity-bound sound; 4 stock pass. Separate
  same-color/sheared rejection cases pass 8/8 main, 2/2 stock. Original actor
  sound exclusion still masked by wrong packet type.
- `ServerGamePacketListenerImpl.handleSetCreativeModeSlot`, `InventoryMenu`:
  52 main (48 pass,4 grid raw-write mismatch), 6 stock pass. Grid failures
  mask further replace/clear mode gates. `SpyglassItem`, `LivingEntity`:
  10 main fixture-blocked; 3 stock pass. One build SIGKILL at 4GiB, then
  one-job retry succeeded; no execution attributed to failed build.
- `ComposterBlock`, `Items`, item references, provider JSON: 122 first-layer,
  13 partial, 3 ready/extract main cases all blocked unsupported state;
  7 stock pass. Random provider accepted only zero or one with exact event
  correspondence; probability distribution remains unverified.
- `BucketItem.use/emptyContents`, `SimpleWaterloggedBlock`, `CampfireBlock`,
  `CandleBlock`: 18 main (12 fixture blocked,4 exact state mismatch,2 actor
  sound exclusion mismatch); 3 stock pass. All drain and later checks masked.
- `audit_batch15_16.py`: separate checks of 45 valid slot rows and 122 exact
  provider registrations. No separate reviewer available. Awaiting approval.

## Batch 17: codec-count boundary candidate / isolated execution

Source `ItemStack.MAP_CODEC` (1..99), optional stream (signed count <=0
returns empty before item/patch), `validatedStreamCodec` encodes via
CODEC, handler checks per-item cap independently. Diamond sword cap1
(Item.Properties.durability), snowball16 (Items), dirt default64
(DataComponents.COMMON_ITEM_COMPONENTS). Main 26 + stock5 registrations.
Two full-crate one-job compiles OOM-killed (second codegen-units512),
shard registration-only patch succeeds. First shard main26 fail unrelated
ping prerequisite; revised candidate replaces ping with fresh authoritative
inventory and keeps positive at-cap control. Revised main18 pass,8 missing
disconnect; revised stock4/5, count100 survival still connected with world
updates through five steps, same as initial. Exact source discrepancy
unresolved; do not count all 8 as stock-confirmed. Later reason/closure/peer
assertions masked. Existing ping/creative hands contracts unchanged. No
independent approval. Batch17 shard evidence separate from batch16 full ledger.
