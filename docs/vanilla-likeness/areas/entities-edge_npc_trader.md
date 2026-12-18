# entities — edge_npc_trader_* (wandering trader lifecycle)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_npc_trader_*.rs`
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_npc_trader_`
Status of every test: **gate-1 validated — ACCEPT (2026-12-15, automated non-author
review; NOT independent human review); integrated on main (`ea0df51`, local, NOT
pushed).** The 8 SmolMC reds are the uniform ENT-TRD-01 `commands.summon.failed`
setup mask (trader absent from `MobKind`), not weakened. LOW backlog findings
(recorded, not integrated blockers): payment-consumed assertion `.unwrap_or(true)`
mitigated vacuity (orb+cursor assertions carry it); lifecycle doc "130 blocks"
vs actual 129.0 geometry; postrevert log lacks embedded hashes.

## Scope and mode

EXPAND (test-only). Production untouched; failures are defect reports.
Isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-trader` at base revision `d747a8a`
(fresh rsync of main HEAD). Files (copy-local registration in
`entities/mod.rs`, after `edge_natspawn_support`):

- `edge_npc_trader_support.rs` — re-exports of `edge_drops_support` drivers
  + trader wire readers + feasibility-trace summary.
- `edge_npc_trader_wire.rs` — area-local decoder for
  `ClientboundMerchantOffersPacket` (harness keeps it as `Cb::Other`;
  decode order cited from `ClientboundMerchantOffersPacket.java:28-38`,
  `MerchantOffers.java:21`, `MerchantOffer.java:201-232`,
  `ItemCost.java:23`).
- `edge_npc_trader_lifecycle.rs` — summon pairing, default zero
  despawn-delay, `DespawnDelay` NBT countdown exactness, `isTrading`
  gate, spawn-egg interact negative, distance/idle despawn gates.
- `edge_npc_trader_trade.rs` — merchant-offers packet field contract,
  full trade (payment → result → XP orb), no-payment negative.
- `edge_npc_trader_persist.rs` — stock-only same-world restart witness
  (`DespawnDelay` round-trip, `edge_persist_support::Rig::stock`).

## Feasibility trace (stock reachability)

Reachable and tested: `/summon` pairing; interact →
`WanderingTrader.mobInteract` (`WanderingTrader.java:98-119`) →
`Merchant.openTradingScreen` (`Merchant.java:39-50`) →
`ClientboundOpenScreenPacket` + `ClientboundMerchantOffersPacket`
(9 offers = 2 buying + 2 uncommon + 5 common, constant `amount` in
`unz/data/minecraft/trade_set/wandering_trader/*.json`); trade via
`ServerboundSelectTradePacket` + result-slot click →
`MerchantResultSlot.onTake` → `notifyTrade` → XP orb `3 + nextInt(4)`;
`DespawnDelay` NBT countdown (`WanderingTrader.java:131-143,199-212`);
restart round-trip (`edge_persist_support::Rig::stock`).

Excluded, source-backed:

| Excluded | Reason (source) |
| --- | --- |
| Natural spawning | `WanderingTraderSpawner.java:46-69,79-119`: gamerule + RNG (`nextInt(100) <= chance`, `nextInt(10) != 0`); first attempt no earlier than tick 24000 (`DEFAULT_SPAWN_DELAY:28`, `DEFAULT_TICK_DELAY:27`). Not deterministically reachable in-budget. |
| Trader-llama pairing on interact | `registerGoals` (`WanderingTrader.java:62-85`) has no llama logic; llamas are leashed only by the spawner (`WanderingTraderSpawner.java:106-108,121-131`), excluded above. The scout's "llama spawn on interact" hypothesis is disproved for this version. |
| `WanderToPositionGoal` | `canUse` needs non-null `wanderTarget` (`WanderingTrader.java:244-248`), set only by the spawner (`:111`); a summon leaves it null (`:54`). |
| Baby-trader interact branch | `AgeableMob.readAdditionalSaveData` (`AgeableMob.java:176-184`) reads `Age`; `WanderingTrader.readAdditionalSaveData:142` clamps `setAge(max(0, age))` — a negative `Age` becomes adult on load, so the `!isBaby()` gate (`:101`) is unreachable through `/summon`. |
| Empty-offer `CONSUME` branch | `WanderingTrader.java:107-109`: offers are lazily generated from the three sets (`:122-128`, constant amounts) and never empty. |
| Potion/milk `UseItemGoal`s, avoid/panic/interact/stroll goals | `WanderingTrader.java:64-85`: random goal selection + unsummorable state (held potion, hostiles, day/night). Not pinnable. |
| Offer CONTENT (which trades) | `AbstractVillager.java:256-289`: RNG selection from 6/16/78-entry pools. Only structural invariants asserted (count, field ranges, `rewardExp = true` for all 100 pool files). |
| Trader XP growth | `AbstractVillager.java:87-89,131`: `getVillagerXp()` always 0, `overrideXp` no-op — nothing to observe. |

Dedup notes: `edge_tame2_llama.rs` pins the **TraderLlama** `DespawnDelay`
override (different class, default 47999, `!isTamed()` gate) — not repeated.
`vehicles_villagers.rs:492` covers a **villager** with empty offers
(`entity.villager.no`, no screen) — not repeated. Wandering-trader
attributes/loot/leash rows (`attr_base_matrix.rs`, `edge_loot2_rows.rs`,
`edge_leash_matrix.rs`) untouched.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Summon pairing | `SummonCommand` → `EntityType.spawn`; `ChunkMap.addEntity` | `trader_summon_pairs_and_never_despawns` (+stock) | AddEntity kind/pos; 200-tick survival |
| Default despawn-delay 0 | `WanderingTrader.java:53-55,207-212` | same | gate `despawnDelay > 0` false forever |
| NBT countdown exact | `:137-143,199-212` | `trader_despawn_delay_nbt_counts_down_exactly` (+stock) | `DespawnDelay:5` → removal at T+5 exactly |
| `isTrading` gate | `:208` + `AbstractVillager.java:107-109` + `MerchantMenu.removed` | `trader_despawn_delay_pauses_while_trading` (+stock) | 5 < 30 frozen window; resume after close (bounded) |
| Distance/idle despawn | `Mob.java:758-777`, `MobCategory.java:8,16`, `WanderingTrader.java:146-148` | `trader_never_despawns_when_player_far_away` (+stock) | 130 blocks (>128 despawn, >32 no-despawn), 700 ticks (noActionTime>600) |
| Spawn-egg interact negative | `WanderingTrader.java:101` → `Mob.java:1285-1287` PASS | `trader_interact_with_spawn_egg_opens_no_screen` (+stock) | no screen/offers; empty-hand control opens screen |
| Offers packet contract | `Merchant.java:39-50`, `WanderingTrader.java:93-95,112`, `AbstractVillager.java:87-89`, trade sets 2/2/5 | `trader_offers_packet_carries_trader_contract` (+stock) | 9 offers; level 1, xp 0, progress false, restock false; per-offer fresh-field invariants |
| Trade execution + XP orb | `MerchantResultSlot.java:64-84`, `MerchantOffer.java:184-194`, `AbstractVillager.java:134-142`, `WanderingTrader.java:151-157` | `trader_trade_pays_result_and_spawns_xp_orb` (+stock) | payment move (slot 0), result (slot 2), yes-sound, 1 orb value ∈[3,6], payment consumed, cursor result |
| No-payment negative | `MerchantContainer.java:112-114`, `AbstractContainerMenu.java:505-512` | `trader_result_click_without_payment_does_nothing` (+stock) | no orb, no sound, empty cursor; positive evidence = open screen + tracked trader |
| Save/load round-trip | `WanderingTrader.java:131-143`; save path per `edge_persist_stock.rs` | `stock_trader_despawn_delay_survives_a_same_world_restart` (stock) | `DespawnDelay:60` survives `stop`→restart; removal at re-pair T+60 exactly |

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-TRD-01 | MISSING | all SmolMC legs | `/summon minecraft:wandering_trader` pairs + runs the lifecycle (`WanderingTrader.java`) | `commands.summon.failed`: `MobKind::from_name` knows only cow/pig/sheep/zombie/skeleton/creeper (`crates/sessions/src/replication/mobs.rs:53-64`) | `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_npc_trader_` |

## Open questions and uncertainties

1. Stock close→resume tick: `MerchantMenu.removed` clears the trading
   player when the close packet is processed; the exact step at which the
   first post-close decrement lands depends on packet-vs-tick ordering on
   the frozen stock server. The gate test asserts bounded arrival, not the
   exact resume tick; the exact countdown is pinned by
   `trader_despawn_delay_nbt_counts_down_exactly` instead.

## Traps found while tracing (this slice)

1. **Freeze before stepping.** The `dual!` stock backend
   (`Backend::stock`) is NOT frozen; every stock test that steps must call
   `b.freeze()` first (the `edge_drops_life::rig` pattern). First Gate-3
   run: unfrozen servers ticked in real time, so `{DespawnDelay:5}`
   traders despawned before the tracking read ("not tracked after summon")
   and `tick step 1` timed out (ENV). After adding `b.freeze()` to all
   eight dual scenarios, the exact-tick model held (persist had passed all
   along — `Rig::stock` freezes).
2. **Buy-side components exist.** `unz/data/minecraft/villager_trade/
   wandering_trader/water_bottle_emerald.json` has `wants.components.
   potion_contents` — the first decoder draft rejected non-empty buy
   predicates and failed on the real packet (325 bytes, one component
   entry). The decoder now parses `potion_contents` payloads locally
   (`PotionContents.java:52`: optional potion VarInt, optional fixed INT
   color, empty effect list, optional name) and fails loudly on any other
   type. The trade scenario trades a plain-cost offer (at most one of the
   nine can be the water bottle: pools are disjoint and per-set duplicates
   are refused, `AbstractVillager.java:246-250`).
3. **Far-away distance must be strictly past the radius.** 130 blocks =
   exactly `128²` distSqr fails the `>` at `Mob.java:765-766`; the test
   uses 131.5 (16641 > 16384).

## Not yet covered (investigated or known, no test)

- Natural-spawn path (`WanderingTraderSpawner`) — RNG/timing excluded
  above; the 48000 default it sets (`:110`) is unreachable without it.
- Llama leashing, wander target, potion/milk goals — see exclusions.
- Offer restock/`maxUses` exhaustion — `canRestock() == false`
  (`Merchant.java:36-38`); no restock path exists for the trader.

## Negative / mutation validation evidence

**Form: expectation-constant control** (the only feasible form — SmolMC has
no wandering-trader production to mutate; the uniform `commands.summon.failed`
mask means there is no SmolMC-side behavior to break). Applied to the
isolated copy, run against live stock 26.3 (`--ignored --test-threads=1`,
`VL_REFERENCE_ROOT` = main checkout), then reverted with sha256 verification
against local log/artifact (`MANIFEST.sha256`).

| Mutant | Change | Result |
| --- | --- | --- |
| M1 | `trader_despawn_delay_nbt_counts_down_exactly`: expected removal `t_add + 5` → `t_add + 4` (off-by-one) | `stock_trader_despawn_delay_exact` FAILED at the intended `removed_at` assertion (`lifecycle.rs:119`, "removed at 80" vs expected 79) — not a setup/timeout failure |
| M2 | `trader_offers_packet_carries_trader_contract`: expected offer count 9 → 10 | `stock_trader_offers_contract` FAILED at `assert_offers_for` ("got 9", `support.rs:176`) |
| Companions | the other 7 stock witnesses on the same mutant build | all `ok` (failures are mutant-specific) |

Log: local log/artifact (`gate4-mutation.log`) (7 passed; 2 failed; rc=101).
Post-revert: hashes match the manifest
(`ed62f2b1…`/`7ca2ccb2…`); `gate4-postrevert.log` re-runs M1's target on
the reverted bytes.

Baseline gate-3 evidence on the same (pre-mutation) bytes:
local log/artifact (`gate3-stock-final.log`) — 9 passed; 0 failed; rc=0;
403.84 s.

## Harness issues and requests

None. The area-local decoder (`edge_npc_trader_wire.rs`) follows the
documented `Cb::Other` + `Event.raw` pattern; no shared-harness change is
needed.
