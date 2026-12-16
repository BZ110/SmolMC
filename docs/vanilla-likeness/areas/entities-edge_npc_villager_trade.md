# entities-edge_npc_villager_trade — villager trade depth

Status (2026-12-16): **gate-1 validated — ACCEPT (automated non-author review;
NOT independent human review); integrated on main (`9af1b9a`, local, NOT
pushed).** The 3 SmolMC reds are the uniform `commands.summon.failed` MISSING
mask (villager absent from `MobKind`), not weakened. Mutation sensitivity
re-run pinned to the integrated bytes (expectation-constant form, labeled).
EXPAND mode: test-only, production untouched. Harness patch (VILLAGER_DATA
arm) rides with disclosure; `assert_healthy_no_villager_data` narrowing is a
follow-up.

## Scope and files

Villager trading contracts not covered elsewhere: the offers packet per
profession/level (incl. NBT restore, level clamp, no-trade-set professions),
the full trade → XP → level-up flow (offers refresh, effect, events), and
the player-hurt entity event.

- `crates/sessions/src/vanilla_likeness/entities/edge_npc_villager_trade_wire.rs` (new) — area-local `ClientboundMerchantOffersPacket` decoder (re-derived from `unz/`, NOT imported from the trader slice).
- `.../edge_npc_villager_trade_support.rs` (new) — drivers re-export from `edge_drops_support`, villager NBT/summon helpers, area-local readers (offers/screens/select_trade/give/sounds/slots/entity events/effect particles).
- `.../edge_npc_villager_trade_offers.rs` (new) — 10-row profession/level matrix.
- `.../edge_npc_villager_trade_flow.rs` (new) — level-up flow + attack event 13.
- `.../mod.rs` — registration after the `edge_npc_trader_*` block (copy only).
- **Harness patch (shared infra, suite-owner APPROVED 2026-12-16):**
  `harness/packets.rs` `read_meta` gains a `VILLAGER_DATA` arm
  (`VillagerData.STREAM_CODEC` = `holderRegistry(VILLAGER_TYPE)` +
  `holderRegistry(VILLAGER_PROFESSION)` + VAR_INT level; `VillagerData.java:34`).
  Diff kept at `docs/vanilla-likeness/areas/entities-edge_npc_villager_trade-harness.patch`.
  **Limitation disclosed:** the patch exposes only the LEVEL as `MetaValue::Int`;
  type/profession ids are consumed, not exposed. The patch rides with the
  slice at integration with this disclosure (edge_raid d9ef2b3 precedent).
  Follow-up note recorded for the suite owner (NOT this task):
  `edge_breed_support`'s assert_healthy exception for villager data can be
  narrowed later.

## Feasibility trace

Reachable on stock (commands + interact + container packets): summon with
`VillagerData`/`Xp` NBT (`SummonCommand.java:50-62` →
`readAdditionalSaveData` `Villager.java:491-517`); interact →
`mobInteract:253-283` → `startTrading:294-299` →
`Merchant.openTradingScreen` → offers packet (`Villager.java:461`;
`showProgressBar` true `AbstractVillager.java:147-149`; `canRestock` true
`Villager.java:330-333`); trade execution (SELECT_TRADE →
`MerchantMenu.tryMoveItems:198-228` → result click →
`MerchantResultSlot.onTake` → `notifyTrade` → `rewardTradeXp:582-604`);
level-up at `NEXT_LEVEL_XP_THRESHOLDS[1] = 10` (`VillagerData.java:20`)
with offers refresh (`updateTrades:862-880` → `:461` re-send); events
13/14 (`Villager.java:607-621`, `:221-225`).

**Excluded (source-backed):**

- **Restock cycle** — `restock()`/`shouldRestock()` (`Villager.java:334,374`)
  have exactly ONE caller: `WorkAtPoi.start`
  (`ai/behavior/WorkAtPoi.java:44-45`). Reaching it needs, in order: a
  claimed JOB_SITE POI (core package `VillagerGoalPackages.java:40-42`), the
  WORK activity window `[2000, 9000)` of each 24000-tick day
  (`unz/data/minecraft/timeline/villager_schedule.json`; `Villager.java:139`
  gates WORK on JOB_SITE presence), proximity ≤ 1.73 blocks to the job site
  AND a per-check `random.nextInt(2) != 0` gate with a 300-tick cooldown
  (`WorkAtPoi.java:24-31`). `restock()` sends NO packet; the only observable
  is `uses` resets surfacing on a later offers re-send. Reachable but not
  deterministically pinnable → NOT authored (open question below).
- thunderHit → witch: `edge_conv_scenarios.rs` S2 covers the same
  `Villager.thunderHit:800-818` path; `setPersistenceRequired` has no packet
  observable.
- Zombie conversion / no-offers interact: `vehicles_villagers.rs` (hard
  conversion; profession-NONE interact).
- Unpaid-result-click negative: trader slice (identical `MerchantMenu`).
- Gossip (`Villager.java:882+`), breeding (`canBreed:684` + `edge_breed*`),
  events 12/42, natural spawning: out of slice (scout directive / other areas).
- Wandering trader: `edge_npc_trader_*` (different class; villager offers
  differ by profession/level + restock semantics + progress/restock flags).

## Scenarios

| Test (smol/stock dual) | Contract | Key sources |
|---|---|---|
| `villager_offers_matrix_profession_level` | 10 rows: librarian L1-L5 (amounts 2/2/2/2/**2** — L5 amount 3 capped by its 2-entry tag pool), farmer L3 (2), L0→clamp 1, `Xp:7` restore, L6 + nitwit → no trade set → `entity.villager.no` + no screen (in-scenario positive trigger); every screen row: fresh counters 0, `max_uses>=1`, `xp>=1`, price multiplier exactly {0.05, 0.2} (the only pool discounts), buy_b absent-or-(book,1), `show_progress`/`can_restock` TRUE | `trade_set/*/level_*.json`, `tags/villager_trade/*`, `VillagerTrade.java:43-46,133`, `VillagerData.java:36-39`, `SoundEvents.java:1682` |
| `villager_trade_levels_up_and_refreshes_offers` | summon `Xp:1` (defeats `ResetProfession`'s `xp == 0` gate — see defects); per trade: exact payment slot, exact result slot, one orb [3,6] ([8,11] on the crossing trade); crossing trade: refreshed packet (level 2, 4 offers, xp == accumulated 10/11), REGENERATION via index-10 effect particles (color 13458603), event 14, payment consumed, cursor holds accumulated results | `Villager.java:582-604,737-746`, `VillagerData.java:20,67-73`, `MerchantMenu.java:198-255`, `AbstractContainerMenu.java:518-541`, `LivingEntity.java:936-942`, `MobEffects.java:25` |
| `villager_player_attack_emits_event_13` | attack → `Cb::EntityEvent{event:13}` ≤5 ticks; villager survives; no merchant screen from an attack | `Villager.java:607-621`, `ServerGamePacketListenerImpl.java:2080+` |

SmolMC masks: `/summon` rejects `villager` (MobKind restriction) →
`commands.summon.failed` setup mask (MISSING) on all three; stock carries
the contract.

## Defects

| ID | Class | Disposition |
|---|---|---|
| ENT-VTG-01 | INFRA | **FIXED** via the suite-owner-approved harness patch (`VILLAGER_DATA` arm); level-only exposure disclosed above. |
| ENT-VTG-02 | INVESTIGATE → resolved (test-side) | Stock SELECT_TRADE no-op root-caused to VANILLA `ResetProfession` (`ResetProfession.java:15-30`): a job-site-less level-1 xp-0 villager is fired on its first brain tick → `setVillagerData(NONE)` nulls `offers` (`Villager.java:556-564`) → regenerated offers empty → `tryMoveItems` size gate no-ops. NOT a production defect. Fixes applied to the TEST (not weakened): summon `Xp:1` (source-backed gate defeat); effect assertion switched to the 26.3 wire truth (mob effects reach clients only via index-10 effect particles — `LivingEntity.java:936-942`; Update/RemoveMobEffect are player/passenger-only); cursor assertion corrected to accumulated results (PICKUP same-item merge, `AbstractContainerMenu.java:518-541`). Evidence: `logs/villager_trade_diag_flow*.log` (re-interact hit `entity.villager.no`; `/data` probe proved the payment server-side; trader control passed, isolating the villager-specific reset). |

## Validation evidence (this copy)

- Gate 1 compile: clean; zero warnings from slice files (one inherited
  warning in `edge_raid_bottle.rs`, untouched). rustfmt (edition 2024) clean.
- Gate 2 SmolMC: 3 registered, 0 passed, 3 failed (uniform approved MISSING
  mask), 3 ignored; rc=101 — `logs/villager_trade_gate2_smolmc_final.log`.
- Gate 3 stock (threads=1, `VL_REFERENCE_ROOT=<repo-root>`):
  **3 passed, 0 failed**; rc=0 — `logs/villager_trade_gate3_stock_final.log`.
- Mutation (expectation-constant form, LABEL per mutation rules; in-copy
  throwaway with byte-verify, not a separate rsync): baseline hash
  `eda2267c…fa4ba` (offers file) → mutant `want_offers: Some(2)→Some(3)` on
  the librarian L5 row → stock matrix FAILED at the intended assertion
  ("expected 3 offers, got 2", support.rs:304), rc=101 → reverted, hash
  identical to baseline → companion re-run PASSED rc=0. Logs:
  `logs/mutation_{baseline_hash,mutant_run,revert_hash,companion_run}.*`.

## Open questions

1. **Restock determinism:** the WorkAtPoi chain (POI claim + WORK window +
   50%/300t gate + ≤1.73 proximity) is source-reachable but not
   deterministically pinnable; `restock()` has a packet observable only when a
   trading player is present (offers re-send, `Villager.java:344-348,450-462`).
   A future slice could author it as a bounded-window invariant test with a
   documented failure probability, or via a pinned-position fixture.
2. **ResetProfession as a contract:** the fire-when-firing conditions
   (job-site-less, xp==0, level≤1 → profession NONE) are vanilla behavior
   discovered here; no slice asserts it yet. Owner: AI/behavior area.
3. Suite-owner follow-up (recorded, not this task): narrow
   `edge_breed_support`'s villager-data exception after the harness patch
   integrates.
