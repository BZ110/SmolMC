# Session state (live)

**Last updated:** 2026-12-10 04:55 EST (America/Toronto), after the entities
E2E wave-1 recovery commit `a13d6fa` and the wave-2 launch (scout, edge_ai,
edge_breed authors, ENT-batch validator running as child sessions). Local, not pushed.

## Current goal

Objective (2026-12-10): resume vanilla-likeness development with the
primary objective of exhaustively expanding the Entities test suite. End to
end. Recover uncommitted entity tests before expanding, use unz/ as the
absolute source of truth, parallel subagents for research/authoring/
independent validation, rigorous source tracing + stock differential +
mutation evidence, never derive expectations from SmolMC or weaken assertions,
and continue immediately to the next uncovered family after each batch.
This is the Entities slice of OUTSTANDING T7; it is test-only (EXPAND mode):
failures are defect reports, production is not touched.

Earlier goal (superseded as primary, still live for its lane): "implement as
much World parity as possible in SmolMC production code; #1 optimization,
#2 green vanilla-likeness tests." The perf-patch integration lane
(`scratchpad/integ/`) is paused while Entities is primary; its `series/`
directory is still empty.

## Done

| Commit | Author | What | Effect |
| --- | --- | --- | --- |
| `ebe6937`, `e5b57d8` | ChatGPT | Chunk streaming, skylight, keep-alive, teleport resend; README stats | World 117 → 160 |
| `719b1ed` | Claude | Command core: ops, console, exact vanilla trees per level (`crates/sessions/data/commands/level0..4.bin`), brigadier-equivalent dispatcher, text components (`crates/protocol-777/src/text.rs`), harness operator/console gates | World 160 → 207 |
| `a3f6b09` | Claude | Full 26.3 item (1,658) and block (35,723 states / 1,286 blocks) registries, O(1) lookups | +1,428 suite passes |
| `87f60fe` | ChatGPT | Parity status docs (also pushed `719b1ed`, `a3f6b09`) | Run 10: 4,325 |
| `d99f024` | Claude | Game rules store (58 rules, `SMOLGR01` sidecar), `/gamerule`, `/difficulty`, `/defaultgamemode` | World 207 → 338, Combat 634 → 646 |
| `fbb5158` | Claude | Mining delayed-destroy on vanilla tick phase | +50 `mining_matrix` passes |
| `c9561fe` | Probably ChatGPT (BZ110 identity) | Parity status refresh for game rules and mining timing | Run 11: 4,518 |
| `790fc34` | Claude | Scoreboard, teams, tags, trigger (prod-scores, merged with one manual conflict in `replication/combat.rs`: kept the gamerule PvP gate and the team lookup) | World +65, Combat +7 (agent-measured); local, not pushed |
| `d557265`, `e47a87e`, `08f2e8f`, `e862496` | Claude | exec, chat, player, env families merged (see In flight) | World 586, Combat 885 |
| `a69b0f4` | Claude | One periodic time sync: the duplicate every-20-ticks full-clock `SetTime` removed; vanilla's empty-map sync stays and records the day time for saves | World 586, Combat 885 (identical pass lists) |
| `4439b60` | Claude | `server.properties` (Java Properties loader/writer, vanilla keys and defaults, write-backs, `--properties`), `max-players` 20 in Login/status/`/list` with `server_full` + `bypassesPlayerLimit`, spawn protection, whitelist/enforce, idle timeout, compression, motd, enable-status, max-world-size, difficulty/gamemode at start. Docs: `docs/SERVER_PROPERTIES.md` | World 589 (+3), Combat 885 |
| `329ae19`, `38e4747` | Claude | Agent 6 crash fixes: command parse depth bounded at 512 nodes; SNBT nesting bounded like vanilla | No VL change (crash/security fixes) |
| `0d9ea77` | Claude | Vanilla relative entity movement packets (move/rotate deltas, position sync beyond 32767, 256-step rotation, head yaw) | World 591 (+2), Combat 885 |
| `032a7e4` | Claude | A missing `gamemode` key in `server.properties` means survival, like vanilla (`docs/SERVER_PROPERTIES.md`) | World 591, Combat 885 |
| `a3fa1b2`, `2e24db0`, `dc56ead` | Claude | Wave 2 c1 MERGED: vanilla `/damage` with damage sources and death messages; item component patches, `/give` and `/item replace` with components, `/enchant`; `/summon` for tnt, lightning and projectiles | World 595, Combat 1,206 (0 lost) |
| `5b05fb5` | Claude | Harness helpers `combat/pvp_support.rs::equip` and `world/edge_move_support.rs::equip_chest` wait for the vanilla `/item replace` key `commands.item.entity.replace.success.single` (c1's "tests believed wrong" item 1), committed with the user's approval | Combat 1,206 (+0): the same 165 tests still fail, now visibly at `argument.entity.notfound.entity` (the player-name selector, see Numbers log) |
| `8649c81` | concurrent agent, committed by Claude | Mob melee allowed in worlds with PvP disabled (player targets stay gated); new m1d probe `pvp_off_allows_zombie_melee_but_blocks_player_melee`. Found uncommitted in the working tree at 03:48; approved for commit | World 595, Combat 1,206 (identical pass lists) |
| `4ef498b`, `014a474`, `0cf1adc`, `8da0735`, `926e14b` | Claude | Wave 2 w2 MERGED (pre-resolved patches `scratchpad/w2resolved/s1..s5.patch`, all applied cleanly with `--3way` on `a6f6b93`): vanilla beds and sleeping (replaces the accepted M4B instant bed skip, maintainer-approved in `4ef498b`); independent End clock, `/time rate` and `of`; level data in the `level.smol` sidecar, which claims save format `SMOLGR02` (`world.smol` stays `SMOLWS08`; `SMOLWS09` is still unclaimed); `/random`, `/stopwatch`, `/version`, `/transfer`, `/playsound`, `/stopsound`, `/stop`, bossbar and `/clear` fixes; Nether portal frames | World 595 → 646 (+51), Combat 1,206 → 1,207 (+1), 0 lost |
| `da5b8b3`, `c47cbc7` | Claude | Wave 2 w1 MERGED (both patches applied cleanly with `--3way` on `4801712`): vanilla movement validation and `allow-flight` (USER-APPROVED replacement of the accepted M3/M4B movement rules: speed overrun corrected instead of disconnect, blocked move reverts to start, mismatched teleport ack handled as movement (approved on 2026-12-09, recorded in `da5b8b3`), recorded as OUTSTANDING D7); `view-distance`, `simulation-distance`, `entity-broadcast-range-percentage` and vanilla tracking ranges, with the library/harness distance kept at 2 by USER DECISION (OUTSTANDING D8) | World 646 → 688 (+42), Combat 1,207, 0 lost |
| `bd33b6e`, `0ad48a4`, `0911a25`, `b50d820`, `7e94823` | Claude | Wave 2 c2 MERGED (`c2-1`..`c2-5` with `--3way` on `3ee7ca4`): vanilla shield blocking and damage order, lenient carried-item slots; status effect lifecycle and `--join-attack-charge` (default 0, vanilla); combat tracker and death messages through one path with c1; combat feedback details; combat effects of enchantments. Conflicts resolved keeping both sides: resistance arithmetic (c2's float order without u8 overflow), help text (`--gamemode` and `--join-attack-charge`), the w2 sleeping-victim wake in both damage paths, and `8649c81`'s mob melee with PvP off plus c2's no-damage sound for player targets. Approved loss (recorded in `7e94823`): the 5 `weapons_catalog::*_spear::full_charge_melee_damage` tests, which contradict vanilla's ignored attack packet for a `PIERCING_WEAPON` | World 688 → 693 (+5), Combat 1,207 → 1,785 (+583, 5 approved losses) |

Push state (verified 20:18): `origin/main` = `c9561fe`, so `d99f024` and
`fbb5158` ARE pushed. GitHub CI passed for `fbb5158`. CI for `c9561fe` was
in progress at 20:18. Check with `gh run list --workflow ci.yml --limit 5`.

## In flight
- 2026-12-10 (~20:20): **edge_targets gate-1 re-audit ACCEPT + T5 stock-failure rework integrated (`968c28d`); gate-4 PENDING.** The fresh non-author validator re-audited the corrected bytes: **ACCEPT (gate-1 only)** — all F-1..F-13 addressed; the movecheck resolution CONFIRMED (traced `collision.rs`/`movecheck.rs`: faithful vanilla inbound validation, not a defect). **Validator SELF-CORRECTED F-4** (coordinator verified against `replication.rs`): SmolMC's mob-tracking gate is `Replica::tracks_entity` (`:81-93`) = chunk gate ∩ distance cap `min(MOB_TRACKING_CHUNKS×16=160, viewDistance×16)`; `MOB_TRACKING_CHUNKS=10` (`:71`) ⇒ **160 IS a real SmolMC term** — the earlier "no 160 cap" framing was wrong; area-doc trap 9 fixed (N-1). **The REQUIRED stock re-run caught a gate-3 defect**: T5's stock witness failed (7/8) — root cause (coordinator verified vs unz/ + `mobs.rs`): vanilla ranks mob targets by **EYE→FEET** distance (`NearestAttackableTargetGoal.findTarget` uses `getEyeY()`; `ServerEntityGetter.getNearestEntity` `distanceToSqr`), so zombie C on the pedestal (eyes y≈66.66) ranked the elevated operator's feet (d²=4.43) over player 3's ground feet (d²=8.06) → targeted the unreachable operator; SmolMC is **feet→feet** (`mobs.rs:890-899`), masking it. Rework (validator's player-UP construction: C at base, p3 on the 1-block pedestal — nearest under BOTH metrics: stock 1.43<4.12, SmolMC 2<8) integrated with N-1..N-6 doc fixes. Main-side verified: compile clean, shard **6/3/8** (designed reds intact, T5 green, `edge_targets_integ_rework.log`), stock **8/8** (author `edge_targets_stock_fix2.log`, EXIT=0). **Candidate DISCREPANCY recorded** (future fidelity slice): SmolMC acquisition feet→feet vs vanilla eye→feet. Also **N-4** (route to COMBAT): SmolMC EASY zombie damage 1.5 vs vanilla 2.5 (`Player.java:689-701`). **gate-4 mutation re-run PENDING** (mut1.log predates the T5 rewrite). Area-doc status remains "Awaiting validation". A doc-integrity catch (stale `stock1.log` claim in the "Stock witness results" section) was routed back to the author + fixed before integration. 5 unpushed (origin/main `e1985e9` via a concurrent push; the coordinator has NOT pushed).
- 2026-12-10 (~19:40): **edge_targets gate-1 corrections integrated (`61869d2`); ENT gate-3 witnesses integrated (`488e7aa`) + fmt-cleaned (`b8c38f4`); movecheck candidate RESOLVED (not a defect).** The fix-cycle author applied all F-1..F-13 (unz-re-verified) and delivered staging-only; the coordinator integrated with a rustfmt reconciliation against the concurrent `83576f5` CI format pass (the author's copy predated it): copied staged->main, ran `rustfmt --edition 2024` (verified rustfmt 1.11.0 IS 83576f5's source — main's files all rustfmt-clean), `git diff` shows corrections only with **zero rewrap-revert** (raw == ignore-whitespace on every file; the wolf control reduced to exactly the F-8 citations + F-10 assert). **movecheck "vertical-landing defect candidate" RESOLVED — NOT a SmolMC defect**: the T5 red's root cause was scenario geometry (the operator's pedestal sat in the eastward move lane; SmolMC movecheck faithfully rubber-bands terrain-blocked moves while stock `tp` bypasses collision); the earlier "1-block landing rejection" text was wrong and is fully corrected; T5 LIMITS documents the backend asymmetry. Integration evidence (build.lock, memused 58804<62000, swap 713<2000): staging==tested-copy byte-identical (6 files); compile clean (`--features vanilla-likeness`); shard **6 pass / 3 fail / 8 ignored** == author fix4 (`edge_targets_integ_fix.log`); the 3 reds are the designed defects with their documented messages (T1 ENT-edge_targets-01 band, T3 ENT-edge_targets-02 pursuit, wolf MobKind mask); **T5 now passes**; all 5 files rustfmt-clean; area-doc status remains "Awaiting validation". **ENT gate-3 (`488e7aa`)**: 6 stock-only witnesses (`ent_stock_witness.rs` ×2 + `ent_stock_witness_arrows.rs` ×4, all `#[ignore]`d) pinning committed ENT-batch contracts (bobber 1200-life persistence, melee-embedded-arrow disconnect, arrow air/water drag bands, 7-tick shakeTime pickup, burning-arrow extinguish); 2 mod lines appended after `mod edge_targets_zombie;`. Evidence (coordinator inspected logs, not summaries): compile clean; SmolMC side **0/0/6** (`ent_stock_integ.log` == author `ent_stock_smol4.log`); stock **6/6** (author `ent_stock_stock6.log`, EXIT=0, 75.55s — bobber witness ran >60s for its >=1300-tick window); 6 `#[ignore]` attrs == 6 test fns (2 extra grep hits were docblock mentions). **Witness fmt fix (`b8c38f4`)**: the witnesses were delivered byte-identical from staging but not rustfmt-clean (import order, rewraps, trailing blank) — normalized with `rustfmt --edition 2024`, every hunk verified formatting-only (lesson: always rustfmt after copying a staging deliverable). **Concurrent repo events (verified non-destructive)**: `83576f5` (rustfmt format pass, `git show -w` = reflow only; post-reformat suite health confirmed via the published `main-83576f5` run) + `e1985e9` (results publish); **origin/main advanced e237634->e1985e9 by a concurrent PUSH** (reflog "update by push" ×2) — the 61 prior local commits are now published; the coordinator has NOT pushed (HEAD `b8c38f4`, 3 unpushed: 488e7aa/61869d2/b8c38f4). **In flight (background)**: validator gate-1 re-audit of the corrected bytes (fresh non-author `[redacted-session]`, evidence A-D + E) + edge_targets **stock re-run (gate-3, REQUIRED** — F-7 added a stock assertion + F-6/F-7 changed T5 stock timing, so the pre-fix 8/8 is stale for T5; author `[redacted-session]` running in the preserved copy under build.lock). **Deferred**: edge_targets mutation re-run (gate-4, recommended — mut1 predates the T5 rewrite); ENT gate-3 stretch tiers; expansion slices edge_persist (P1) etc. held for a freed slot. No push (3 unpushed).
- 2026-12-10 (~17:00): **edge_targets gate-1 REJECT (documentation/derivation) → fix cycle running; ENT gate-3 relaunched.** The fresh non-author validator (`[redacted-session]`, source-only) returned gate-1 **REJECT as written**, framed as a **documentation/derivation reject, NOT test-design** — vanilla contracts sound, nearly every numeric expectation correct, T5's vertical-bound arithmetic exactly verified, and the mutation kill arithmetically verified. **REQUIRED fixes**: F-1 (`RandomSource.triangle` is `(mean,spread)` symmetric-open, `RandomSource.java:62-64` → no-NBT zombie FOLLOW_RANGE is the OPEN interval **(30.98025, 39.01975)**, not `[35, 39.01975)`; self-check documents a false range + under-pins the floor — validator self-corrected its own earlier "31.14525" slip to 30.98025; no assertion invalidated); F-2 (T2's DETECTS unsupportable — an over-acquiring backend needs ~202t to close 48→1.43 vs a ~104-134t window; **doc-only fix, test NOT strengthened**; the negative is not vacuous — phase-3 + control positive retain power); F-3 (coordinate-vs-gap confusion — `HOME=[0.5,64,0.5]` so summon-at-N is gap N−0.5; T1 24.0/576.0, T4 8.0 d²=64.0-exact-inclusive, T3 stale "37"→38/~36.6 true, creeper+skeleton 27.0/margin 11.0, T2 world edge 13.5/edge x=32; T4's mutation non-discriminator narrative FALSE — no drift needed); F-4 (trap-9 "`min(160,32)`" wrong twice — SmolMC has NO per-type term (`tracks()` per-axis chunk capped `viewDistance*16`), vanilla yields 128 not 160 (`clientTrackingRange(8)`; the 160 is WOLF `EntityTypes.java:347`, unspawnable); Chebyshev-per-axis-chunk NOT Euclidean; conclusion =32 survives); F-5 (false "no world tick between the steps" — `backend.rs:179/:183` tick once per `move_player` on both backends, contradicting the candidate's own trap-3; + T3 phase-d stale-`zpos` guard — re-read after the step). **RECOMMENDED**: F-6 (T5 `tick_bulk(150)` can kill the control player), F-7 (T5 negative lacks per-subject positive — add a 1-block-pedestal control pair), F-13 (skeleton "EVERY seed" margin thin ~2-30t). **INFO**: F-8 (14-row citation table), F-9 ("0.23 blocks/tick" is an assumption), F-10 (EASY difficulty load-bearing but unasserted). Full report + exact validator replacement text in `scratchpad/entities/VALIDATION_ENT_BATCH.md` §"edge_targets GATE-1 REVIEW". **Fix cycle**: resumed the edge_targets author (`[redacted-session]`) to apply F-1..F-13 + re-run the SmolMC shard (light); the heavy stock re-run is deferred/flagged (F-7 adds a stock assertion → required before edge_targets gate-3). **Evidence A-D collected by the coordinator**: A snapshot identity (HEAD `b960e250…`, `git diff e453e20..HEAD` for the 7 files empty, `core.worktree` unset); B gate-2 (`edge_targets_integ.log` 6/3/8, `self_check … ok`); C gate-3 stock (author `edge_targets_stock1.log` **8/8 EXIT=0** incl. the load-bearing wolf witness); D gate-4 (`mut1.log` confirms the T2 kill via the 8.5-block control d²=72.25>64; main `mobs.rs` git diff empty — **and the throwaway mut copy had been left MUTATED (`d2<=64.0` line 898), coordinator reverted it, shasums now match `db41283e…`, working copy clean too**). **ENT gate-3**: the first author (`[redacted-session]`) **died with zero artifacts** — it created the fresh copy `/tmp/vl-work/ent-stock` (verified fresh: edge_targets present, mod.rs identical to main, mobs.rs clean) but wrote no witnesses/registration/build (a setup/context death before building, NOT memory) — **relaunched fresh** (`[redacted-session]`) reusing the fresh copy with incremental-staging + Tier-1-1/1-2-priority mitigations. **edge_targets stays integrated (`e453e20`) but is NOT gate-1-validated** (area-doc "awaiting validation" is accurate). Two authors active (fix cycle light + gate-3 heavy, serialized via build.lock, both self-gating; memused 61120/62000, swap 417). No push (60 unpushed).
- 2026-12-10 (~16:30): **edge_targets integrated (`e453e20`).** Range/distance boundary matrix + acquisition bands (the 16-35 band probe edge_ai flagged). Author delivered STAGING-ONLY (isolated copy `/tmp/vl-work/ent-edge_targets`); coordinator verified staging↔copy byte-identity (6 files, `diff -q` clean) + main clean (0 edge_targets files/refs), copied as-authored, registered 5 mod lines additively after `mod edge_evt_stock`. 8 scenarios: zombie band-acquire @24.5 / beyond-range @48 + phase-3 re-approach guard / pursuit-target-loss / mustSee LOS gate / attack-box vertical bound; creeper 16; skeleton 16; wolf stock-first owner-retaliation LOS gate. **Backend finding verified at source (not the summary)**: `LIBRARY_VIEW_DISTANCE = 2` (`properties.rs:754`, accepted M1-M4B arena radius) pins `view_distance = simulation_distance = 2` chunks; `player_view_distance` clamps any client request to `[2,2]` (`lib.rs:730-736`); entity tracking caps at `viewDistance * 16 = 32` blocks (`world/src/lib.rs:222-229`). `sim_tick_mobs` (`mobs.rs:780-824`) iterates ALL mobs with NO sim-distance filter → a far mob is still ticked/damageable outside the tracking set, validating T2's beyond-range row. (Author trap-9's `min(160, 32)` has a spurious 160 term — no such cap exists in this path; noted for the gate-1 correction pass; area doc left as-authored for byte-identity.) Integration (build.lock + memused=60324<62000): compile clean with `--features vanilla-likeness` (39.59s, zero errors/warnings — NOTE the first `cargo check` without the feature was a 0.17s FALSE pass; the modules are `#[cfg(all(test, unix, feature = "vanilla-likeness"))]` lib.rs:42); SmolMC shard **6 pass / 3 fail / 8 ignored** (`edge_targets_integ.log`, 5.11s, EXIT=101) == author smol5; the 3 reds are designed (T1 band ENT-edge_targets-01, T3 pursuit -02, wolf fixture mask -03); stock 8/8 is author evidence (`edge_targets_stock1.log`). 0-lost: full entities namespace → **98/99 baseline pass**; the 1 "missing" (`projectile_matrix::melee_attack_on_arrow_never_removes_it`) is a STALE baseline name renamed in prior `9eccc06` → `melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked` (ran as the known CMB-27 designed red) — no edge_targets regression (additive). **Awaiting gate-1** (fresh non-author validator to be queued). Also corrected 2 stale HANDOFF status lines (edge_breed "Awaiting gate-1"→wave-3 validated; edge_evt "re-audit pending"→ACCEPT full `e84b9cd`). In flight: edge_targets gate-1 review (to launch). ENT gate-3 still queued (held: memory + a heavy resident — "fewer under resource pressure"). No push (59 unpushed).
- 2026-12-10 (~14:30): **edge_evt gate-1 VALIDATED (ACCEPT full).** The fresh non-author validator's gate-1 source review returned **ACCEPT conditional on F-1** (a doc-only defect-row error — the ENT-edge_evt-03 row said "five families" but omitted code 9 `pvp::finish_using_item`; coordinator confirmed the emitter exists at `pvp.rs:577-582` (`Encoder::new(0x22)` + `o.byte(9)`) consumed at `replication/combat.rs:3463`). Corrections F-1/F-2/F-3 applied (`8e62370`, comment/doc-only, compile check clean) and the text-only re-audit **confirmed all three → edge_evt gate-1 ACCEPT (full)**. Both optional validator closures satisfied: R-1 staging↔main byte-identity (verified at integration; main now intentionally ahead by the surgical `8e62370`) + R-2 derive idempotency (`edge_evt_derive.py` regenerated `edge_evt_rows.rs` with an EMPTY git diff — the 73-row matrix is fully reproducible from unz/). Area-doc status lines flipped to "gate-1 validated — ACCEPT (2026-12-10)" (main :8, STATUS :306, 15 per-row) + the stale "nothing integrated" line corrected. F-4 (ocelot window-level positive evidence)/F-5/F-6/D-2 deferred non-blocking. **edge_evt has cleared gate-1** (gates 2/3/4 rest on author-run logs, cross-checked consistent). In flight: edge_targets authoring (`[redacted-session]`). ENT gate-3 queued (held for a freed slot — memory ~99% + edge_targets active). No push.
- 2026-12-10 (~14:00): **edge_evt integrated (`4935258`).** EntityEvent catalog: 73 codes from EntityEvent.java (0..=72) = 64 constants + 8 unused numbers (29,30,33,36,37,43,44,57) + non-catalog code 0 (Arrow.java:89 pickup); Q4 answered (constants exist past 32 up to BOAT_LAUNCH=72). Generated rows matrix (`edge_evt_rows.rs`, 1110 L, 73 rows) via `edge_evt_derive.py` (708 L, drift-guarded + runtime unz guard) + 6 catalog anchors (sync `#[test]`) + 4 dual SmolMC scenarios + 11 dual stock-first scenarios. Author delivered **STAGING-ONLY** (main untouched — the first author to follow the staging rule); coordinator copied byte-identical + registered (mod.rs additive). SmolMC **9 pass / 12 fail / 15 ignored** (9 = 6 anchors + 3 negatives; 12 red = 2 behavioral defects + 10 setup masks); stock **15/15** green (`edge_evt_stock3.log`, 284 s, lineage 8→12→15 — every stock failure fixed from unz/, never weakened); mutation controls **4/4 killed** for the right reasons (M1 HAND_READ 32→33, M2 gap-list +31, M3 negative→presence flip, M4 stale citation → drift guard). Defect groups: ENT-edge_evt-01 (snowball impact never broadcasts event 3 — SmolMC `replication/entities.rs:728-762` handles player targets only; stock twin green), -02 (honey landing 54 missing — SmolMC drops the AI cow but has no fallOn/landing path), -03 (systemic: SmolMC's EntityEvent surface is only {3-on-death, 10, 22/23, 24–28, 47–52}). Integration: whole-crate compile clean (2m05s); SmolMC run 9/12/15 == author smol5; 0-lost verified (edge_sync2 anchor ok + cow NoAI-mask unchanged — edge_evt compiled against edge_phys_support `dual` + edge_sync2_support STILL). **Awaiting gate-1** — a FRESH non-author validator session (`[redacted-session]`) is reviewing it (independent of the wave-3 batch; read-only; the prior context-rich validator `[redacted-session]` stays idle for future batched reviews). **edge_targets authoring** (vl-author `[redacted-session]`; was mid-build during the integration run — serialized via build.lock). **ENT gate-3** still queued (held: edge_targets active + memory ~98%, "fewer under resource pressure"); launch into the next freed slot. No push (55 unpushed).
- 2026-12-10 (~13:30): **Wave-3 gate-1 VALIDATED.** The gate-1 source review (read-only validator, non-author) + a text-only re-audit returned **ACCEPT for all four slices**: edge_sync2 (`40a1fec`), edge_ai (`95f43a5`), edge_ride (`c72334c`), edge_breed (`eb90d32`). No test-logic / assertion-strength / tolerance / vacuity / formula defect in any slice; only six LOW/INFO text/citation/status findings (F1 haltTrack cite `:137`→`:120-123`; F2/F2b registration-count wording; F3 `doMobLoot`→`mobGriefing`/`mobDrops`; F4 broken `Creeper.java:1604-1607`→`ClientboundSoundPacket.java:14,27-29`; F5 premature self-attestation→honest pending), all applied in `92b8b6b` (compile check clean 8.5s) and the status lines flipped to "gate-1 validated — ACCEPT (2026-12-10)" in `3573acc` (no stale "Awaiting validation" remains). Ledger: `scratchpad/entities/VALIDATION_ENT_BATCH.md` (gate-1 addendum + re-audit result). **edge_targets LAUNCHED** (fresh vl-author `[redacted-session]`; range/distance boundary matrix + the 16-35 acquisition-band probe edge_ai flagged; staging-not-main prompt). **edge_evt still authoring** (EntityEvent catalog). **ENT gate-3** stock-witness pass queued (staged `NEXT_ent_gate3_stock_PROMPT.md`, E3-ranked: Tier 1 fishing-persistence + melee-disconnect pins first) — held for a freed slot (memory-gated; two authors active, "fewer under resource pressure"); gate-4 mutations (E4 M1-M7) follow gate-3. edge_ride's SmolMC-side unmasking (ENT-edge_ride-01/02) + edge_sync2's H2/H3 stay outstanding as production/coverage gaps (not validation gaps). No push (53 unpushed).
- 2026-12-10 (~13:00): **edge_breed integrated (`eb90d32`).** 26 lifecycle scenarios (breeding 6 / growth 4 / tame 6 / transform 7 / interact 3) + support + area doc `entities-edge_breed.md`; dual! stock witnesses (26 `#[ignore]`d, macro-emitted). SmolMC **1 pass / 25 fail / 26 ignored** (9 defect groups ENT-edge_breed-01..09, first-failure classes documented); stock 26.3 **26/26** green (lineage 15→20→25→26 — every stock failure fixed from unz/, none weakened). Source-derived fixes this slice: charged-creeper witness is `minecraft:player_explosion` (`DamageSources.explosion` 256-257 + `DamageTypes.java:55`), NOT `minecraft:explosion`, + the fire-cooldown DamageEvent swallow (`hurtServer` 1293-1307 partial path) fixed with a y=66 ceiling over the blast area; parity-AI windows (`Mob.serverAiStep` Mob.java:784-806 alternates `(tickCount+id)%2`; BreedGoal/EatBlockGoal advance on alternate real ticks → baby at feed+58..61, not +29-31). `assert_healthy_no_villager_data` = narrow documented exception (VILLAGER_DATA harness-codec gap only; all other decode errors + the connection check unchanged). Integration evidence: files byte-identical to the validated copy; mod.rs additive only; whole-crate compile clean (33s); SmolMC run 1/25/26 == author smol9; 0-lost verified on the shared-infra subset (edge_drops_support self-check + edge_drops_xpsrc ×3 + edge_sync_support anchor all `ok`, identical to recovered-run1.pass). **Awaiting gate-1 source review + gate-3/4.** In flight: edge_evt authoring (EntityEvent catalog). **Next (memory-gated):** batched gate-1 validator review (edge_sync2/ai/ride staged message; edge_breed to queue), edge_targets (staged prompt), ENT gate-3 stock-witness pass (staged prompt). No push without authorization (50 unpushed).
- 2026-12-10 (~11:50): **Wave-3 integration checkpoint.** Committed: edge_sync2 (`40a1fec`, 1/1/1), edge_ai (`95f43a5`, 6/5/10 + stock 10/10), edge_ride (`c72334c`, 1/18/18 + stock 18/18, two mutation controls killed); edge_drops fully stock-verified 82/82 (xpsrc gain-delta fix `41ea2b2`). In flight: edge_breed — parity-AI discovery (`Mob.serverAiStep` Mob.java:784-806 alternates `(tickCount+id)%2`; goals without `requiresUpdateEveryTick` advance on alternate real ticks, explaining the +59 breeding count / sheep-eat miss / late eat-start); smol8 1/25/26, stock3 (26-rerun) in progress; edge_evt authoring (4 files). **Memory pressure** (memused 59,472/62,000, swap 758) + edge_breed's active stock tests → holding a third-child launch (fewer under pressure). **Next (memory permitting):** edge_targets (range-boundary matrix + the 16-35 acquisition-band probe edge_ai flagged; staged-not-main prompt) + batched gate-1 validator review of edge_sync2/ai/ride (reuse the idle validator session); ENT gate-3 stock-witness pass (validator E3) + edge_persist queued.
- 2026-12-10: **Entities E2E recovery + wave 2 (current primary).** Recovered
  both unfinished authoring waves into the worktree and committed as `a13d6fa`
  (35 files, +14,306): the ENT batch (`fishing_deep`, `lifecycle_deep`,
  `loot_xp_matrix`, `projectile_matrix`; byte-identical to the deleted ENT-*
  copies, ENT-LIFE report preserved at `scratchpad/entities/`) and the wave-1
  edge batches (23 `edge_*` files + 4 area docs from `/tmp/vl-work/ent-edge_*`;
  docs placeholders filled from logs, marked reconstructed). One setup fix:
  edge_drops' `/item replace` helper expected
  `commands.item.entity.set.success.single`; vanilla replies
  `commands.item.entity.replace.success.single.known_item`
  (`EntityItemAccessor.java:73,85-86`) — unblocks its 10 stock witnesses for a
  **pending rerun**. Integrated entities shard baseline: **719 registered, 99
  passed, 410 failed, 210 ignored** (`scratchpad/recovered-entities-run1.log`),
  0 lost passes / 0 new failures outside the new modules vs the 292-test wave-1
  run. Wave-2 children: vl-scout **DONE 2026-12-10** — the full inventory is
  saved at `scratchpad/entities/SCOUT_INVENTORY.md` (spawn-capability table,
  coverage matrix A-K, top-10 ranked slices, 14 exclusions, duplication map,
  7 open questions; key facts: SmolMC spawns only the 6 MobKinds + 6 non-mob
  summonables, `MAX_MOBS=64`, selectors players-only, no `/ride`/`/attribute`,
  no mob persistence — P1 slices that work with that set are `edge_sync2`,
  `edge_evt`, `edge_targets`, `edge_breed`, `edge_persist`). vl-author
  `edge_ai` (session [redacted-session]), vl-author `edge_breed`
  ([redacted-session]), vl-author `edge_ride` **launched 05:35**
  (stock-first vehicles/mounts, scout rows F1/F2/F4;
  [redacted-session]), vl-validator ENT batch source-only audit
  ([redacted-session] → `scratchpad/entities/VALIDATION_ENT_BATCH.md`).
   In flight: edge_drops stock closeout history — rerun1 **77/82** (the 5
   mining-XP witnesses failed on advancement-toast noise: stock fires
   `chat.type.advancement.challenge` for the netherite-hoe give; `is_noise`
   now skips `chat.type.advancement.*`), verify-job rerun2 **81/82**
   (`edge_drops_stock_rerun2.log`): 4 mining witnesses greened;
   `stock_sculk_mined_with_hoe_drops_one_xp_at_block_centre` failed with a
   NEW source-explained measurement bug — "mining sculk gave 101 XP, vanilla
   1..=1": the witness measured the ABSOLUTE `SetExperience` total, but
   granting a netherite tool synchronously fires `obtain_netherite_hoe`
   (`InventoryChangeTrigger` via `ServerPlayer.java:383` `slotChanged`;
   `rewards.experience: 100` in
   `data/minecraft/advancement/husbandry/obtain_netherite_hoe.json`) = 100 +
   the 1-XP orb (`SculkBlock.java:21` `ConstantInt.of(1)`). SmolMC has no
   advancements so its twin was unaffected. Coordinator fix in
   `mining()`: XP GAIN DELTA over a setup baseline (the `furnace_row`
   pattern already in the file) + the orbs-collected wait now also requires
   the expected delta; rerun queued (`edge_drops_xpsrc_fix_{smol,stock}.log`,
   job `edge_drops_xpsrc_fix.sh`). **ENT verify job DONE 09:39:**
   fishing_deep 1 pass / 3 fail — the corrected T1 fails EXACTLY as the
   validator predicted ("RemoveEntities arrived at Some(1201)" = SmolMC's
   monotonic counter vs vanilla {0,1} life oscillation — designed
   discrepancy report), loot_xp_matrix 7/9 and projectile_matrix 4/5 match
   the area docs, and the corrected melee test now correctly reports the
   CMB-27 defect instead of a false pass. Control: the established
   `combat::edge_melee_validation::attacking_stuck_arrow_disconnects`
   (= `arrow_target` contract) is red at its disconnect assertion on current
   SmolMC — independent confirmation that the corrected projectile_matrix
   test aligns with the suite. **ENT validator DONE 06:40:** lifecycle_deep
   8/8 and loot_xp_matrix 16/16 source-accepted; fishing_deep T1 and the
   projectile_matrix melee test REJECTED (wrong vanilla expectations — bobber
   dry-ground persistence per the onGround oscillation; attacking a plain arrow
   disconnects per handleAttack/redirectable_projectile tag, matching the
   established `combat/edge_melee_validation::arrow_target` contract). Both
   corrected and committed as `9eccc06` after I re-verified the citations in
   `unz/` myself; the validator confirmed the melee "ok" was a false pass
   fossilizing CMB-27/CMB-edge_melee-11. The validator also confirmed three
   REAL SmolMC discrepancies the candidates detect (arrow water inertia 0.99
   in water, embedded-arrow pickup lockout +1 tick, missing lava↔arrow
   ignition) and the bite-window blocker (bobber rests ~0.15 above the 8/9
   water surface ⇒ `blockPosition()` = air). Re-audit of the corrections
   ACCEPT ("CORRECTED → re-audited", ledger `885b000`). Queued next: validators for the wave-2 batches,
  ENT-batch stock witnesses (the ENT-* files have none — a gap against the
  brief; to be authored after the validator returns), then the scout's ranked
  slices (`edge_sync2`, `edge_evt`, `edge_targets`, `edge_persist`, then P2:
  `edge_proj`, `edge_fish2`, `edge_loot2`, `edge_conv`; P3/wave 4:
  `edge_trade`, `edge_raid`, `edge_tame`, `edge_natspawn` per the user
  priority list).
  Resolved 2026-12-10: ENT-edge_spawn-06 is a DISCREPANCY, not a tracking
  artifact — SmolMC caps each world at `MAX_MOBS = 64` mobs
  (`replication/mobs.rs:22,426-428`; summons past the cap silently do not
  spawn although `/summon` replied success), and both tests hit exactly 64
  observed AddEntity packets. Vanilla `/summon` has no global cap. Recorded
  in areas/entities-edge_spawn.md.
  Session suspension note (08:32): the first verify-job window expired
  during a ~1.5 h session suspension and aborted; the stale lock from the
  dead edge_ai build job was legitimately taken over by edge_breed (active
  test process at 08:32). Verify job restarted with a 3-hour window
  (pid 32888); edge_ai notified to retry (its slice code is final: 5 files
  + doc, first shard run 2/10/11 at 05:59). **Wave 3 launched 08:35:**
  vl-author `edge_sync2` (per-type cadence/tracking/metadata/attribute
  matrices, scout rows H1-H3, stock-first for non-spawnable types;
  session [redacted-session]) — children at the 4 cap:
  edge_ai, edge_breed, edge_ride, edge_sync2. edge_ride progress: 3 files
  + builds + 2 stock runs + a stock push diagnostic (08:23). edge_breed
  progress: 6 files + area doc, SmolMC shard running at 08:32.
  ENT-* and ENTITIES copies deleted (112 GB freed); ent-edge_* copies kept
  until their docs are integrated.
- 2026-12-10 **memory constraint (operational):** the session's resident
  32 GiB Splash model holds ~35-49 GB wired (it grows with the number of
  concurrent agent sessions), so machine baseline usage is ~53-61 GB and
  `buildgate.sh` (admits below 48,128 MB) can never admit a job.
  Recalibrated manual protocol in force (sent to all wave-2 children at
  05:05, swap-first refinement 05:20): one heavy cargo job at a time via
  the lock dir `scratchpad/entities/build.lock` (mkdir-based; stale > 2 h
  may be cleared); proceed when swap used < 2,000 MB AND memused < 62,000
  MB, otherwise wait (30 min bounded) — the memused floor is a last-resort
  guard only, because the resident model holds 35-49 GB wired with idle
  release off; `CARGO_BUILD_JOBS=2 nice -n 10`; `--test-threads=4` (SmolMC)
  / 2 (stock); if swap used > 4,000 MB, stop starting jobs and report
  (thrashing guard, the 12-09 incident signature). The user's 56 GB total
  limit is structurally exceeded by the inference backend during multi-agent
  concurrency; builds are serialized and swap-monitored to protect the
  machine instead. `memwatch.sh` is not running (it only acts on buildgate
  slots). Restart it if buildgate becomes usable again.
- 2026-12-09: c2 merged (bd33b6e..7e94823, docs 6daaaf3): World 693, Combat 1,785, workspace 284/0. Integration agent now in /tmp/vl-work/integ (not main, entity agents are running): stage 0 = /item fix (ctx.entities("targets") vs vanilla arg name "target", ItemCommands.java:64; blocks ~167 combat tests), then perf patches in agent7 order; output format-patch series to scratchpad/integ/series/, applied to main by the coordinator with git am. (series/ still empty 2026-12-10; lane paused while Entities E2E is primary.)
- 2026-12-09: Proceeding autonomously: Decision: started Entities E2E authoring early, in parallel with the c2 merge (test-only, isolated copies, staged at scratchpad/entities/staging, merged into main only AFTER the production push so the run/push step is unaffected). Brief: scratchpad/entities/ENTITIES_EDGE_BRIEF.md. Wave 1 slices running: edge_drops (items/XP orbs), edge_spawn (summon/spawners/despawn), edge_phys (physics/hazards), edge_sync (wire format). Queued wave 2: edge_ai (mob behaviour), edge_ride (vehicles/riding/leash), edge_breed (breeding/taming/villagers).

- 2026-12-09: c2 MERGED (maintainer-approved merge, recorded in `7e94823`; see the Done table and Numbers log; logs and pass lists in scratchpad/merge-c2/logs). Next: perf patch integration in the agreed order, then the user plan (full run, README + push, Entities E2E).

Five production command-family subagents, each in an isolated copy
`/tmp/vl-work/prod-<family>`, base `719b1ed`. Each delivers
`docs/vanilla-likeness/prod-<family>.patch`. Brief:
`docs/PROD_FAMILY_BRIEF.md`. Command API: `docs/COMMAND_CORE.md`.

| Family | Scope | Patch status (20:18) |
| --- | --- | --- |
| scores | scoreboard, teams, tags, trigger | MERGED as `790fc34` |
| env | weather, worldborder, tick, seed, forceload | MERGED as `e862496`. Conflicts in `commands/mod.rs`, `lib.rs` (respawn: difficulty packet then border/weather; join packet count 13), `m1d_probe.rs`, `replication.rs` (kept `AdvanceTime`/`CommandBlocks` + `EnvWake`, rules + env fields, epoch + env Hub args), `replication/combat.rs` (border refusal before the spectator restriction), `replication/ui.rs`. Integration: `env::EnvState` reads `advance_weather` from `gamerules::of(world)` each tick (setter and server-wide flag removed); `/gamerule advance_weather` sends `WorldOp::EnvWake`; the join clock rate is 0 while `advance_time` is false. Skeleton arrow spread now `14 - 4*difficulty` (fixes flaky `combat::edge_mobs_skeleton::skeleton_arrow_launch_speed_hard`). World shard runs need `--skip natural_rain_starts_by_game_time_180000 --skip natural_rain_lasts_12001_to_24001_ticks --skip edge_waudit_env_weather_clear_default_duration` (600 s watchdog) |
| player | xp, gamemode incl. spectator, spawnpoint, setworldspawn, kill | MERGED as `08f2e8f`. Save format `SMOLWS08` (unclaimed before). Game-mode overlap resolved to ONE path: the connection's `Delivery::GameMode` handler (`lib.rs`) drops an unchanged mode, sends abilities, its own UPDATE_GAME_MODE, GameEvent 3, abilities, and queues UPDATE_GAME_MODE for the other listed instance members via `Lease::broadcast_others`; `replication/ui.rs` only forwards the op (chat's racy `g.mode` guard and `announce_mode` removed; player's `ops.send_to` loop and `info_game_mode` removed). F3+F4 (0x05) uses chat's pre-decode branch with player's `change_game_mode_request` decoding (unknown id = survival, malformed = decode-failure disconnect). `play_login_with_rules` gained the previous-mode argument |
| exec | setblock, fill, clone, execute, data, function, datapack | MERGED as `d557265` (score access ported to `scoreboard::Board`; limits read from game rules) |
| chat | PlayerChat relay, /msg family, join/leave messages, PlayerInfo actions, kick/ban/whitelist/save, suggestions, pick item | MERGED as `e47a87e`. Conflicts in `commands/mod.rs` (kept `Board`/exec `Core` + `admin`, merged handler table), `commands/ops.rs` (kept `team` + `address`), `lib.rs` (`Board::join` replaces `ops.join`; join packet count 10). `/teammsg` now uses `scoreboard::Board` teams |

Already merged (patch files stay untracked in `docs/vanilla-likeness/`):
`prod-command-core`, `prod-items-blocks`, `prod-gamerules`, `prod-mining`.
Do not re-apply them.

USER DECISION (2026-12-09): the test harness and library view distance stays at 2 chunks. The two tests that assume a harness at view distance 10 stay red and are recorded as harness assumptions.

## USER PLAN after all current work (2026-12-09 ~04:10)

Post-merge plan: 1. Run tests again 2. Push to main
(with README updates) 3. Start development on END TO END tests for Entities.
"Everything" means these merges into main:
- the c1 gate
- w2
- c2
- w1
- the verified perf patches (agents 1-8)
- agent 9, if agent 7 re-verifies it

Then:
1. Run a full suite run and a test-by-test regression check against the
   last run.
2. Refresh the README and test-status, then push to origin main. The push is
   pre-approved by that message, and CI must be confirmed green.
3. Begin Entities end-to-end vanilla-likeness test authoring, the same way as
   the Combat/World coverage work: tests from unz/ with stock witnesses,
   failures are defect reports, and SmolMC is not fixed in that task.

## Wave 2: World + Combat (started 2026-12-09 ~00:30 UTC)

The user authorized it ("Start wave on both World and Combat at the same
time. Make SmolMC highly configurable, make sure you follow milestone
procedures"). The brief is
`$SCRATCHPAD/wave/WAVE_BRIEF.md`. Four
agents work in copies `/tmp/vl-work/wave-{w1,w2,c1,c2}` (each a git archive of
`e237634`):
- w1: movement, net, chunks, view/simulation distance
- w2: dimensions, environment, world commands
- c1: /damage, /item, /enchant, components, /summon NBT
- c2: combat mechanics

Patches and reports go to `scratchpad/wave/`. Every behaviour gets a config
surface with the vanilla default. Each stage carries the AGENTS.md milestone
items (acceptance, evidence, resource profile, compatibility, rollback).
Merge the patches one at a time with `--3way`, with zero regressions in the
World and Combat shards. Watch for two agents both claiming save format
`SMOLWS09`. Base numbers (run 12): World 589, Combat 885.

Status (05:30): c1 MERGED (`a3fa1b2`, `2e24db0`, `dc56ead`; gate World 595,
Combat 1,206, 0 lost). w2 MERGED (`4ef498b`..`926e14b`; World 646, Combat
1,207, 0 lost). w1 MERGED (`da5b8b3`, `c47cbc7`; World 688, Combat 1,207,
0 lost). Save-format claims so far: w2 `SMOLGR02` (`level.smol` sidecar);
w1 none; `SMOLWS09` unclaimed. `/tmp/vl-work/wave-w2` and `wave-w1` deleted.
c2 MERGED (09:15: `bd33b6e`, `0ad48a4`, `0911a25`, `b50d820`, `7e94823`;
World 693, Combat 1,785; only the 5 user-approved spear losses); c2 claims no
save format. `/tmp/vl-work/wave-c2` deleted. All four wave-2 lanes are merged.
Next: perf patches.

## Side job: performance initiative (started 2026-12-08 ~22:00)

The user asked for seven performance agents (world/terrain, networking,
simulation, memory, runtime, adversarial scalability, benchmark/verification).
This is a side job; passing tests stays the main objective. The shared brief is
`$SCRATCHPAD/perf/PERF_BRIEF.md`. Each
agent's copy is `/tmp/vl-work/perf-<N>`, a `git archive` of `e862496` with its
own git repo. Deliverables (`agent<N>-report.md`, `agent<N>-*.patch`, and
agent 7's `agent7-verification.md`) go to that perf folder, NOT into the repo.
Merge a perf patch only after agent 7 accepts it with numbers, one at a time,
with `--3way`, and with the World/Combat shards showing zero regressions. Agent 6 finished (2026-12-08 late): 6 fix patches plus 1 probe patch. Two of them, `agent6-parse-depth` and `agent6-snbt-depth`, fix whole-process stack-overflow aborts from 32 KB command or SNBT input. They are correctness and security fixes, merged without a perf verdict: both MERGED (2026-12-09) as `329ae19` (parse depth: the command parser stops at 512 nested nodes with `command.unknown.argument`) and `38e4747` (SNBT: nesting beyond 512 is rejected with `arguments.nbtpath.too_deep`). Both applied cleanly with `--3way`, with no conflicts. Agent 6's report lists ten unfixed issues, N1 to N10, for scheduling. Agents 1, 3 and 4 have also finished; their reports are in the perf folder. Overlap: agent 1's `lighting-concurrency` and agent 3's `incremental-skylight` both change lighting. Merge agent 3 first, since it makes skylight about 100x cheaper, then re-measure whether agent 1's concurrency patch still pays for its cost to login threads. Merge agent 4's `chunk-scratch` and `destroy-forget` before `fanout-buffers` (optional; it costs memory). USER DECISION (2026-12-08): "If you can make it pass tests, then yes" covers (a) vanilla relative-move packets and (b) a missing `gamemode` key meaning survival. DONE (2026-12-09): (a) MERGED as `0d9ea77` ("feat: vanilla relative entity movement packets") and (b) as `032a7e4` ("fix: default game mode survival like vanilla"); both applied cleanly with `--3way` on `38e4747`, no conflicts. Gate: World 591, Combat 885, entities 59, protocol 26, 0 lost passes against run 12. The copy `/tmp/vl-work/vanilla-move` is deleted. If
the scratchpad is wiped, the copies under /tmp/vl-work/perf-* still hold the
work as git commits.

### Perf verification complete (agent 7, 2026-12-09 ~03:30)

Verdicts are in `scratchpad/perf/agent7-verification.md`. Every gate passed
with 0 lost tests.

ACCEPT:
- agent3-lighting-all (best)
- the agent2 stack (transport, view-staging, chunk-staging)
- agent1-replication-diff
- agent4-chunk-scratch
- agent5-flush-yield
- agent3-entity-viewer-sync
- agent1-lighting-concurrency, ONLY on top of agent3-lighting
- agent5-worker-threads (opt-in)
- agent4-destroy-forget
- agent6's remaining four fixes
- the agent8 stack

REJECT: agent4-fanout-buffers (superseded by agent2-view-staging).

These pairs conflict and need a rebase:
- agent2-view-staging with agent5-flush-yield
- agent2-chunk-staging with agent4-chunk-scratch
- agent4-destroy-forget with agent6-destroy-events
- agent6-fanout-share with agent5-flush-yield

Integrate one patch at a time on main, AFTER the wave merges in flight,
with World and Combat zero-regression gates.

Known flaky tests: `combat::edge_melee_sweep::diagonal_move_0_18_no_sweep`,
`combat::edge_mobs_skeleton::shield_blocks_skeleton_arrow` (failed once under
load after w2, passed 5 of 5 reruns),
`world::gamerules_modes::gamerule_mob_drops_false_suppresses_cow_loot`,
`blocks::fluids::water_spread_is_not_delayed_by_concurrent_lighting`, and the
workspace test `m1d_probe::server_ui_slash_commands_and_bridge_1_5` (c2 merge,
stage 3: failed once under load with a w1 `floating too long` kick, then passed
3 of 3 alone and in the full rerun).

## Next steps (ordered)

- 2026-12-08 ~21:20: exec is MERGED as `d557265` (World shard 411 → 430, no regressions; workspace tests green). Player, env and chat patches come after it, merged one at a time. Chat is READY (`prod-chat.patch`, 20:5x): World 207→254 on 719b1ed (agent-measured), expect `--3way` conflicts in `commands/mod.rs`, `commands/ops.rs` and `lib.rs`. After merging chat: point /teammsg at `scoreboard::Board` teams. Player is READY too (`prod-player.patch`): World 207→264 and Combat 634→643 on 719b1ed (agent-measured). It adds save format `SMOLWS08` (players' game mode, XP and spawn). Merge order: chat, then player. OVERLAP WARNING: chat (`replication/ui.rs`) and player (`lib.rs`) both implement the game-mode-change PlayerInfo `UPDATE_GAME_MODE` broadcast and "unchanged mode sends nothing". Keep ONE, or every game-mode change sends duplicate packets; check `edge_social_tablist` and `edge_social_gamemode` after merging. DONE in `4439b60` (see docs/SERVER_PROPERTIES.md for honoured vs kept keys): USER DECISION (2026-12-08): the default max players becomes 20 (vanilla), and SmolMC must be configurable for EVERY vanilla server.properties setting (max-players, spawn-protection, view/simulation distance, difficulty, gamemode, pvp, motd, whitelist, etc.), with matching tests as the priority. After the family merges: add a vanilla-compatible `server.properties` loader and CLI overrides, enforce max-players at login with the vanilla `multiplayer.disconnect.server_full` kick (ops bypass via `bypassesPlayerLimit`), report it in Login and /list, and make the harness Login use the same value.

1. **First, fix the git worktree trap** (see Known pitfalls #1). Check that
   `git config --get core.worktree` prints nothing.
2. Merge the ready patches one at a time (scores, exec, then the others as
   they arrive). For each: `git apply --3way -p1`, resolve conflicts against
   `d99f024`/`fbb5158` (patches are based on `719b1ed`), then fmt, clippy
   `-D warnings`, targeted tests, commit with the BZ110 identity.
3. After each merge, run the World and Combat shards. Compare with the last
   row of the Numbers log. Investigate every regression. Append a row.
4. Record the deliberate deviations in docs (COMMAND_CORE.md / HANDOFF.md /
   OUTSTANDING.md), if not already there:
   - SmolMC-only `/world` is not in the vanilla trees. It runs for level ≥2.
   - Mining delayed destroy keeps the M3/M4B rule "progress since START
     reaches 1.0", not vanilla's `delayedTickStart` quirk (anti-exploit).
   - Default inventory puts an iron sword in slot 36 (vanilla: empty hand).
     POLICY (OUTSTANDING D2).
5. Run the local CI, push to `origin main` only after it passes, and confirm
   GitHub CI.
6. Run the full suite, then refresh the README and test-status page (see How to
   resume).
7. Update this file.

## How to resume

```sh
cd $REPO_ROOT
git config --get core.worktree          # must print nothing
git log --oneline -10 && git status     # another agent may have committed
ls -lT docs/vanilla-likeness/prod-*.patch
ls /tmp/vl-work/                        # agent copies and logs
```

Merge one patch (main checkout, only when no agent runs cargo here):

```sh
git apply --3way -p1 docs/vanilla-likeness/prod-<family>.patch
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
# targeted tests for the family, then:
GIT_AUTHOR_NAME=BZ110 GIT_AUTHOR_EMAIL=49293139+BZ110@users.noreply.github.com \
GIT_COMMITTER_NAME=BZ110 GIT_COMMITTER_EMAIL=49293139+BZ110@users.noreply.github.com \
git -c user.name=BZ110 -c user.email=49293139+BZ110@users.noreply.github.com commit -m "..."
```

Shards:

```sh
scripts/vanilla_likeness/test.sh vanilla_likeness::world:: -- --test-threads=8
scripts/vanilla_likeness/test.sh vanilla_likeness::combat:: -- --test-threads=8
```

Local CI (same as `.github/workflows/ci.yml`):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked \
  --config 'profile.test.package.smolmc-world.opt-level=1' -- --test-threads=2
git push origin main
gh run list --workflow ci.yml --limit 5
```

Full suite and README refresh: follow "Record another run" in
`docs/vanilla-likeness/test-status/README.md`. Add `--test-threads=8`
after the `--`.

## Key files and conventions

- `AGENTS.md`: binding rules. `OUTSTANDING.md`: priorities and maintainer
  decisions D1–D5.
- `docs/vanilla-likeness/HANDOFF.md`: suite history, newest section first.
- `docs/vanilla-likeness/test-status/README.md`: latest per-category table
  and run history.
- `docs/PROD_FAMILY_BRIEF.md`: agent brief (base, rules, validation,
  delivery). `docs/COMMAND_CORE.md`: command API and handler coverage.
- Command trees: `crates/sessions/data/commands/level0..4.bin`. Handlers:
  `crates/sessions/src/commands/`. Game rules: `crates/sessions/src/gamerules.rs`.
- Tests are the specification: `crates/sessions/src/vanilla_likeness/`.
  Area docs: `docs/vanilla-likeness/areas/`. Vanilla behaviour comes only
  from `unz/net/minecraft` and `unz/data`. Never edit test expectations or
  the harness.
- Isolated copies: `scripts/vanilla_likeness/isolated_copy.sh <COPY>`, then
  `eval "$(scripts/vanilla_likeness/isolated_copy.sh --env)"` inside it.
  The copies exclude `.git`.
- Commits: BZ110 noreply identity only (see `CLAUDE.md`).

## Known pitfalls

- **Memory (2026-12-09):** about 7 parallel agents exhausted the 64 GB Mac's
  application memory (swap at 14 of 15 GB). Every agent's cargo and test
  command must go through
  `$SCRATCHPAD/buildgate.sh <cmd>`,
  which allows 3 heavy jobs at once with `CARGO_BUILD_JOBS=4`. Use at most 4
  test threads. Keep benchmark processes under about 4 GB RSS. USER LIMIT: total memory must stay at or below 56 GB. The gate admits a new job only while used memory (anonymous + wired + compressor, from `scratchpad/memused.sh`) is under 42 GB. The watchdog `scratchpad/memwatch.sh` (run with nohup; log `memwatch.log`) SIGSTOPs the youngest gated job above 52 GB and resumes it below 46 GB. Restart it after a reboot.

- **Disk space (2026-12-08):** the user's disk filled up: 415 GB of
  `/tmp/vl-work` copies, each with a 6-19 GB `target/`, plus 52 GB in the
  repo's `target/`. Cleanup freed about 224 GB. Rules now: delete an agent's
  copy (or at least its `target/`) as soon as its patch is merged; brief
  agents to remove their scratch copies and verify dirs when done; check
  `df -h /System/Volumes/Data` before launching agents that build.

- **2026-12-08 20:16 incident (resolved).** The exec agent set
  `core.worktree = /private/tmp/vl-work/prod-exec` in the MAIN repo's
  `.git/config`. That redirected every git command in the main checkout and
  made `git status` show ~78 fake changes and "packfile index unavailable"
  errors. The setting was unset at 20:21, and `git fsck --full` and
  `verify-pack` then passed. A full `.git` backup is at
  `target/git-backup-20261208-202019`. A hard-linked clone at
  `/tmp/vl-work/applycheck` shared pack files and was deleted. Before any git
  write, check that `git config --get core.worktree` prints nothing. Agents
  must never run `git config` on the main repo, and must clone with
  `--no-hardlinks`.

1. **`core.worktree` trap (found 20:18).** The main repo's `.git/config`
   has `core.worktree = /private/tmp/vl-work/prod-exec`. It was set at
   20:16:54, the same time `prod-exec.patch` was written. Probably an agent
   diffing its `.git`-less copy did this. While it is set, every `git`
   command in the main checkout reads and writes the prod-exec copy:
   `git status` shows ~78 bogus changes, and `git add`/`commit` would
   capture the agent's tree. Fix (main session, after confirming no agent
   still relies on it): `git config --unset core.worktree`. Until then,
   use `git --work-tree=$REPO_ROOT ...`. Tell agents
   to use `git --git-dir=... --work-tree=...` flags, never `git config`.
2. Patches are based on `719b1ed`, but main now has `d99f024`, `fbb5158`
   and `c9561fe`. Use `--3way`. Expect conflicts in
   `commands/handlers.rs`, `commands/mod.rs`, `lib.rs` and replication.
3. ChatGPT/Codex commits and pushes on its own. Re-check `git log` before
   committing or pushing, and do not overwrite its doc refreshes.
4. Tests that contradict vanilla stay unedited and need a reviewer:
   `gamerules_catalog::gamerule_roundtrip_send_command_feedback`,
   `edge_dims_level::difficulty_persists_across_restart`, plus the
   "Existing tests the slices believe are wrong" lists in
   `docs/vanilla-likeness/areas/combat.md` and `world.md` (OUTSTANDING D3).
5. Harness gap: the harness `serve_post_login` builds its own Login
   (`play_login_with_mode`), so two tests do not see Login game-rule flags
   (`reduced_debug_info`, `immediate_respawn`). Production uses
   `login::play_login_with_rules`.
6. Never run cargo in the main checkout while agents build in
   `/tmp/vl-work`. The shared target dir and locks interfere.
7. Agent-measured numbers come from isolated copies at other bases. Treat
   them as indicative. Only full runs recorded in test-status are canonical.

## Numbers log

Append one row per test run. Mark the source: **main** (main session in
this checkout), **agent** (a subagent's isolated copy), or **README**
(a recorded full snapshot).

| When (Toronto) | Revision | Scope | Passed | Executed | Source / notes |
| --- | --- | --- | ---: | ---: | --- |
| 2026-12-08 | `7ecf851` | World shard | 117 | 1,056 | baseline before production work |
| 2026-12-08 | `e5b57d8` | World shard | 160 | 1,056 | after ChatGPT chunk/skylight work |
| 2026-12-08 | `7ecf851` | Full suite (run 8, world-edge-complete) | 2,813 | 12,328 | README |
| 2026-12-08 | `719b1ed` | World shard | 207 | 1,056 | after command core. Combat baseline 634 |
| 2026-12-08 | items/blocks patch | Full suite | 4,276 | 12,328 | agent-measured |
| 2026-12-08 | `a3f6b09` | Full suite (run 10, command-core-registries) | 4,325 | 12,328 | README |
| 2026-12-08 | gamerules patch | World / Combat shards | 338 / 646 | 1,056 / 2,668 | agent-measured |
| 2026-12-08 | mining patch (pre-gamerules) | Full suite | 4,375 | 12,328 | agent-measured, before gamerules merge |
| 2026-12-08 | `fbb5158` | Full suite (run 11, game-rules-mining) | 4,518 | 12,328 | README. Category rows: World 346, Combat 865. The README "Combat" category is not the `combat::` shard (646), so compare shards only with shards |
| 2026-12-08 | `2c567bf` | World shard | 411 | 1,056 | main (HEAD before exec merge, baseline copy) |
| 2026-12-08 | `d557265` | World shard | 430 | 1,056 | main. Exec merge: +19, 0 regressions. Targeted: score_arithmetic 28/28, gamerules_catalog 115/116 (known-wrong `gamerule_roundtrip_send_command_feedback`), combat::pvp_teams 7/7. Workspace CI step: 235 passed, 0 failed, 11 ignored |
| 2026-12-08 | chat merge (on `44f0834`) | World / Combat shards | 478 / 874 | 1,056 / 2,668 | main. Baseline at `44f0834`: World 430, Combat 874. Chat: World +48 (incl. `edge_session_msg::teammsg_requires_team_and_reaches_only_members`), Combat +0, 0 regressions. Workspace CI step: 242 passed, 0 failed, 12 ignored |
| 2026-12-08 | player merge (on `e47a87e`) | World / Combat shards | 535 / 883 | 1,056 / 2,668 | main. Player: World +57, Combat +9, 0 regressions. Still failing: `edge_social_tablist::rejoin_login_keeps_game_mode_and_previous` (also failed in the agent's copy). Workspace CI step: 248 passed, 0 failed, 12 ignored |
| 2026-12-08 | env merge (on `08f2e8f`) | World / Combat shards | 586 / 885 | 1,053 / 2,668 | main. World run with the three 180k-tick weather tests skipped (all three failed before). Env: World +51, Combat +2, 0 regressions (`skeleton_arrow_launch_speed_hard` failed 3 of 4 runs until the arrow spread followed difficulty; then 5/5 and kept). Known-wrong, left failing: `weather::weather_cycle_and_command_exist_in_server_protocol`, `weather_deep::weather_{rain,thunder,clear}_ramps`. Workspace CI step: 254 passed, 0 failed, 13 ignored |
| 2026-12-08 | one time sync (on `e862496`) | World / Combat shards | 586 / 885 | 1,053 / 2,668 | main. Removed the duplicate every-20-ticks full-clock `SetTime` (`tick_world_time`); the periodic sync is now only vanilla's empty-clock-map packet (`env_tick`), which also records the running day time for saves. Pass lists identical to the env merge (0 new, 0 lost) |
| 2026-12-08 | server.properties (on `a69b0f4`) | World / Combat shards | 589 / 885 | 1,053 / 2,668 | main. World +3 (`edge_session_playerlist::{server_data_default_motd_without_icon_and_max_players_twenty,list_and_list_uuids_exact_format}`, `edge_cmds_world::list_uuids_nonop_formats_name_and_uuid`), Combat +0, 0 lost. `edge_wres_perm_spawn` still stops at the harness `smolmc_options` gate (see docs/SERVER_PROPERTIES.md and world-edge_wres.md WLD-edge_wres-02). First World attempt was killed by SIGTERM during build+run (external), rerun clean. Workspace CI step: 259 passed, 0 failed, 13 ignored |
| 2026-12-08 | `4439b60` | Full suite (run 12, production-families) | 4,786 | 12,325 | README. `--test-threads=8`, three 180,000-tick weather tests skipped (registrations 14,013 with their stock witnesses). Test-by-test against run 11 (`game-rules-mining.tsv`): 268 new passes, 0 tests that passed before fail now, so no flake reruns were needed. Categories: World 589, Combat 885, Protocol 26, Survival 105; Blocks, Crafting, Entities and Items unchanged |
| 2026-12-09 | agent 6 crash fixes (`329ae19` + `38e4747`, on `e237634`) | Workspace CI step + targeted VL modules | 261 / 131 | 261 / 194 | main. fmt and clippy `-D warnings` clean. Workspace: 261 passed, 0 failed, 13 ignored (259 plus the new `dispatch::tests::deeply_redirected_commands_fail_without_overflowing_the_stack` and `snbt::tests::nesting_is_bounded_by_the_nbt_depth_limit`). VL modules `world::{commands,edge_cmds,edge_waudit_cmd,edge_waudit_fn,score_arithmetic}` and `combat::pvp_teams` (prefix filters): 49+30+12+5+28+7 = 131 passed, identical test by test to run 12's pass list (0 lost, 0 new) |
| 2026-12-09 | `032a7e4` (vanilla-move: `0d9ea77` + `032a7e4`, on `38e4747`) | Workspace CI step | 264 | 264 | main. fmt and clippy `-D warnings` clean. 264 passed, 0 failed, 13 ignored (261 plus the 3 new unit tests from the two patches) |
| 2026-12-09 | `032a7e4` | World / Combat / entities / protocol shards | 591 / 885 / 59 / 26 | 1,053 / 2,668 / 245 / 97 | main, `--test-threads=4`, `CARGO_TARGET_DIR=target/vl-check`, World with the three 180k-tick weather skips. Test by test against run 12 (`production-families/now-pass.txt`): 0 lost in every shard; new: `world::edge_chunks_track::{move_delta_32767_is_relative_and_32768_is_position_sync,rotation_is_quantised_to_256_steps_and_head_follows_yaw_only}`. Combat, entities and protocol pass lists identical to run 12 |
| 2026-12-09 | `dc56ead` (c1 gate A) + `5b05fb5` (gate B) | World / Combat shards | 595 / 1,206 | 1,053 / 2,668 | main (coordinator). Gate A at `dc56ead` against `032a7e4`: World 591 → 595 (+4: `commands_matrix::damage_command_deals_exact_amount_and_damage_type`, `edge_waudit_net_rules::{projectiles_can_break_blocks_false_keeps_pot,tnt_explodes_false_discards_without_explosion,tnt_explodes_true_explodes}`), Combat 885 → 1,206 (+321), 0 lost. Gate B (World after `5b05fb5`): 595, identical. Workspace CI step: 270 passed, 0 failed, 13 ignored |
| 2026-12-09 | `8649c81` | Workspace CI step + World / Combat shards | 271 / 595 / 1,206 | 271 / 1,053 / 2,668 | main. fmt, clippy `-D warnings` clean. Workspace: 271 passed, 0 failed, 13 ignored (incl. new `m1d_probe::pvp_off_allows_zombie_melee_but_blocks_player_melee`). Shards `--test-threads=4`, `target/vl-check`, World with the three weather skips: pass lists identical test by test to gate B (World) and gate A (Combat): 0 lost, 0 new. The helper fix `5b05fb5` gained no Combat passes: the 165 tests that equip a component item through `pvp_support::equip` fail because SmolMC answers `/item replace entity PvpDefender ...` with `argument.entity.notfound.entity` (167 occurrences both before and after the fix); the feedback key was never the blocker. Production defect for a later lane |
| 2026-12-09 | `926e14b` (w2 merged, on `a6f6b93`) | Workspace CI step + World / Combat shards | 274 / 646 / 1,207 | 274 / 1,053 / 2,668 | main. fmt, clippy `-D warnings` clean. Workspace: 274 passed, 0 failed, 13 ignored. Shards `--test-threads=4`, `target/vl-check`, World with the three weather skips, test by test against the `8649c81` gate: World +51, 0 lost (`edge_env_sleep` 16, `edge_dims_portal` 6, `edge_waudit_cmd_server` 6, `edge_waudit_env_sleep` 5, `edge_dims_level` 3, `edge_env_time` 3, 2 each `edge_social_bossbar`, `edge_waudit_cmd_feedback`, `edge_wres_misc_sleep`, `edge_wres_rst_weather`, `multiplayer_races`, 1 each `edge_cmds_parse`, `edge_wres_rst_level`); Combat +1 (`edge_audit_states::damage_wakes_sleeping_player`). Shard run printed 1,206: `combat::edge_mobs_skeleton::shield_blocks_skeleton_arrow` failed once under load (`arrow blocked or landed` not reached in 400 ticks) and passed 5 of 5 reruns (3 alone with `--exact --test-threads=1`, 2 in its module at 4 threads), so it is counted as passing and is a new known flaky test |
| 2026-12-09 | `c47cbc7` (w1 merged, on `4801712`) | Workspace CI step + World / Combat shards | 279 / 688 / 1,207 | 279 / 1,053 / 2,668 | main. fmt, clippy `-D warnings` clean. Workspace: 279 passed, 0 failed, 13 ignored. Shards `--test-threads=4`, `target/vl-check`, World with the three weather skips, test by test against the post-w2 lists: World +42, 0 lost (`edge_move_speed` 12, `edge_move_wrongly` 9, `edge_move_teleport` 6, 3 each `edge_chunks_batch`, `edge_chunks_view`, 2 each `edge_chunks_track`, `edge_move_float`, `movement`, `movement_deep`, 1 `commands_deep`; same count as w1 measured on its base, 589 → 631); Combat identical (1,207, 0 lost, 0 new) |
| 2026-12-09 | `0ad48a4` (c2 stage 2) | Workspace CI step + World / Combat shards | 281 / 692 / 1,456 | 281 / 1,053 / 2,668 | main (c2 merge). Shards `--test-threads=4`, `target/vl-check`, World with the three weather skips. Against w1 (`merge-w2/logs/w1-*.pass`): World +4, Combat +249, 0 lost. Stage 1 gate (`bd33b6e`): 279 passed, 0 failed |
| 2026-12-09 | `7e94823` (c2 stage 5, final) | Workspace CI step + World / Combat shards | 284 / 693 / 1,785 | 284 / 1,053 / 2,668 | main (c2 merge). fmt and clippy `-D warnings` clean at every stage; workspace 279 / 281 / 283 / 283 / 284 passed, 0 failed, 13 ignored at stages 1-5 (stage 3's first run failed `m1d_probe::server_ui_slash_commands_and_bridge_1_5` once under load, a w1 float kick; 3 of 3 alone and the full rerun passed). Against w1: World +5 (`edge_move_command::fall_flying_with_levitation_does_not_start`, `edge_move_float::slow_falling_does_not_exempt_from_float_kick`, `edge_move_wrongly::weaving_cobweb_shortfall_above_limit_reverted`, `edge_waudit_cmd_entities::effect_multiple_and_failure_keys`, `protocol_edge::attacking_self_entity_id_disconnects_with_invalid_entity`), 0 lost; Combat +583, lost only the 5 user-approved `weapons_catalog::{wooden,stone,copper,iron,golden}_spear::full_charge_melee_damage` (the diamond and netherite rows passed at stage 2 and fail again after stage 3, the same contradiction). `/item replace entity <name>` still answers `argument.entity.notfound.entity` (167 occurrences): `commands/combat.rs::item` reads `ctx.entities("targets")`, but vanilla 26.3 names that argument `target` (`ItemCommands.TARGET_PROVIDERS = ArgProvider.buildList("target", ...)`, `EntityItemAccessor.PROVIDER`), so the lookup finds no argument. Not fixed (production defect for a later lane) |
| 2026-12-10 | `a13d6fa` (entities E2E recovery) | entities shard | 99 | 719 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/recovered-entities-run1.log`. 719 registered (292 wave-1 + 427 recovered edge_*), 99 passed, 410 failed, 210 ignored (opt-in stock witnesses). Against the 2026-12-10 03:13 wave-1 full run (292 tests, 75 passed): 0 lost passes, 0 new failures outside the new modules; the 203 new failures are all `edge_*` first-failure defect reports (edge_drops 5/101/82, edge_spawn 8/36/43, edge_phys 10/43/52, edge_sync 1/23/23 pass/fail/ignored). The build predates the edge_drops support-key fix (a `/item replace` feedback key), which cannot change SmolMC-side results (the setup fails earlier at `argument.entity.notfound.entity`); the stock rerun of the 10 unblocked witnesses is pending. Run under the manual memory protocol (buildgate unadmittable while the 32 GiB model is resident); `CARGO_BUILD_JOBS=2` |
| 2026-12-10 | `8717a26` + corrections `9eccc06`/`885b000` | ENT corrections verification (`ent_correction_verify.sh`) | 23 / 81 | 55 SmolMC + 82 stock | main (coordinator), `--test-threads=1`, logs `scratchpad/entities/ent_verify_*.log`, job done 09:39. SmolMC modules: fishing_deep 1/4 (corrected T1 `bobber_on_dry_ground...` fails EXACTLY as predicted: "RemoveEntities arrived at Some(1201)" = designed discrepancy report), lifecycle_deep 2/8, loot_xp_matrix 7/16, projectile_matrix 4/9 (corrected melee test now correctly red = CMB-27 report, no longer a false pass), control `combat::edge_melee_validation` 9/18 (the established `attacking_stuck_arrow_disconnects` = `arrow_target` is red at its disconnect assertion — independent confirmation). Stock closeout `edge_drops_stock_rerun2.log`: **81/82** (toast-noise fix greened 4 of the 5 mining witnesses; `stock_sculk_mined_with_hoe...` failed 101 vs 1..=1 = obtain_netherite_hoe advancement reward 100 XP + orb 1, measurement bug — fixed to a gain-delta). Fix verified same day (`edge_drops_xpsrc_fix_{smol,stock}.log`): stock module rerun **9/9 rc=0** (edge_drops now 82/82 witnesses green); SmolMC shard 3/28/9 with a pass list identical to run1 (0 lost; the sculk-hoe twin still fails at the ENT-edge_drops-04 setup gate, delta path unexercised until the production `/item replace` defect is fixed) |
| 2026-12-10 | `40a1fec` (edge_sync2 integrated) | edge_sync2 shard | 1 | 3 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_sync2_integ.log`. 3 registered (161-row generated EntityTypes matrix + anchor + 60-tick witness): anchor `matrix_anchor_values_match_entitytypes_java` ok; `stationary_cow_position_refreshes_every_60_ticks` fails as the documented NoAI setup mask (SmolMC `/summon` ignores mob NBT, ENT-edge_sync-04 family); stock witness ignored here — the author's stock run proved the cadence 1/1 (`edge_sync2_stock1.log`), and the author's mutant control killed a tracking-range misparse. Integration reproduces the author's counts exactly (1/1/1) |
| 2026-12-10 | `95f43a5` (edge_ai integrated) | edge_ai shard | 6 | 21 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_ai_integ.log`. 21 registered (10 SmolMC scenarios + 1 self-check + 10 ignored stock witnesses). Integration reproduces the author's smol3 exactly: 6 passed / 5 failed / 10 ignored. Passes = support self-check, T2 nearest-target (trap-9 stepped-move fix: SmolMC rubber-bands >10-block packets per movecheck.rs), creeper swell LOS, zombie head-yaw, pig+sheep panic. The 5 reds are 3 sourced defect groups, each stock-confirmed vanilla-correct: ENT-edge_ai-01 (HurtByTargetGoal ignoreInvisibilityTesting retaliation — SmolMC skips invisible players, mobs.rs:799), ENT-edge_ai-02 (no TemptGoal held-food attraction), ENT-edge_ai-03 (no mob ambient sounds within the 1000-baseTick bound, Mob.java:327). Stock 10/10 green (edge_ai_stock1.log) + T2 geometry re-validated on stock (t2b) |
| 2026-12-10 | `c72334c` (edge_ride integrated) | edge_ride shard | 1 | 37 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_ride_integ.log`. 37 registered (18 dual scenarios + 1 port self-check + 18 ignored stock witnesses). Integration reproduces the author's report exactly: 1 passed (self-check) / 18 failed / 18 ignored. All 18 SmolMC reds are summon-masked defect reports: ENT-edge_ride-01 (`/summon` admits only the 6 non-mob types, no boat/minecart — commands/handlers.rs summented + MobKind::from_name) + ENT-edge_ride-02 (redstone_block does not power an activator rail). The stock witnesses are the only signal until those fix: 18/18 green (edge_ride_stock6.log). Two mutation controls caught + reverted (furnace_run renormalisation cap, OldMinecartBehavior.moveAlongTrack:166-169, motion saturates at 2.496; flat_coast 0.96 decay). Area-doc Counts line says "0 stock-ignored" but the run shows 18 ignored — flagged for the gate-1 validator |
| 2026-12-10 | `eb90d32` (edge_breed integrated) | edge_breed shard | 1 | 52 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_breed_integ.log`. 52 registered (26 dual scenarios × [1 SmolMC test + 1 `#[ignore]`d stock witness], macro-emitted via the shared `dual!`). Integration reproduces the author's smol9 exactly: 1 passed (the sheep-regrowth scenario) / 25 failed / 26 ignored; whole-crate compile clean (33s). The 25 SmolMC reds are 9 sourced defect groups (ENT-edge_breed-01..09): no love/breeding code (EntityEvent 18 never observed), `/summon` ignores `Age` + creeper `{powered,ignited}` NBT, MobKind restriction (wolf/cat/ocelot/parrot/villager/ZV unsummonable → `commands.summon.failed`), lightning affects players only, no drowned conversion (ConversionTracker absent); ENT-edge_breed-07 RESOLVED (was a parity-AI test-window artifact), -08/-09 are by-design discrepancy reports. Stock 26.3: **26/26 green** (`edge_breed_stock4.log`, lineage 15→20→25→26 — every stock failure fixed from unz/, none weakened). Two source-derived creeper-witness fixes: blast is `minecraft:player_explosion` (`DamageSources.explosion` 256-257 picks PLAYER_EXPLOSION when cause+entity non-null; registry key DamageTypes.java:55), NOT `minecraft:explosion`; and the fire-cooldown DamageEvent swallow (`hurtServer` 1293-1307 partial path, `tookFullDamage=false`) fixed with a y=66 ceiling over the blast area. Parity-AI windows: `Mob.serverAiStep` (Mob.java:784-806) alternates `(tickCount+id)%2`; BreedGoal/EatBlockGoal advance on alternate real ticks → baby at feed+58..61, sheep eat at +34-36. `assert_healthy_no_villager_data` = narrow documented exception (VILLAGER_DATA harness-codec gap only; other decode errors + connection check unchanged), used by the 2 ZV scenarios. 0-lost verified on the shared-infra subset (edge_drops_support self-check + edge_drops_xpsrc ×3 + edge_sync_support anchor all `ok`, identical to recovered-run1.pass). Files byte-identical to the validated copy; mod.rs additive only |
| 2026-12-10 | `4935258` (edge_evt integrated) | edge_evt shard | 9 | 36 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_evt_integ.log`. 36 registered = 6 catalog anchors (sync `#[test]`, integrity checks incl. a runtime unz drift guard) + 15 dual scenarios × [1 SmolMC test + 1 `#[ignore]`d stock witness] (4 smolmc-reachable + 11 stock-first). Integration reproduces the author's smol5 exactly: 9 passed / 12 failed / 15 ignored; whole-crate compile clean (2m05s). The 9 passes = 6 catalog anchors + 3 negatives; the 12 reds = 2 behavioral defects (ENT-edge_evt-01 snowball impact never broadcasts event 3 — SmolMC replication/entities.rs:728-762 handles player targets only, stock twin green; ENT-edge_evt-02 honey landing 54 missing — SmolMC drops the AI cow but has no fallOn/landing-event path) + 10 documented setup masks of the systemic ENT-edge_evt-03 (SmolMC's EntityEvent surface is only {3-on-death, 10, 22/23, 24–28, 47–52}; all other catalog codes unimplemented). Stock 26.3: **15/15 green** (`edge_evt_stock3.log`, 284 s, `--test-threads=1`; lineage 8→12→15 — every stock failure fixed from unz/, never weakened). Mutation controls 4/4 killed for the right reasons (M1 HAND_READ 32→33 → constants anchor red; M2 gap-list +31 → coverage anchor red; M3 negative→presence flip → red with live event dump; M4 stale citation line 99999 → drift guard red "file has 723 lines"). Q4 answered: EntityEvent constants exist past 32 up to BOAT_LAUNCH=72 (73 codes 0..=72 = 64 constants + 8 unused numbers 29,30,33,36,37,43,44,57 + non-catalog code 0 Arrow.java:89); 80 literal + 17 indirect emission sites hand-verified; dead code 5, 68. Author delivered STAGING-ONLY (main untouched — first author to follow the staging rule); coordinator copied byte-identical + registered (mod.rs additive). 0-lost verified (edge_sync2 anchor ok + cow NoAI-mask unchanged; edge_evt compiled against edge_phys_support `dual` + edge_sync2_support STILL) |
| 2026-12-10 | `e453e20` (edge_targets integrated) | edge_targets shard | 6 | 17 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_targets_integ.log`. 17 registered (9 non-ignored = 8 scenarios + 1 self-check; 8 ignored stock witnesses). Integration reproduces the author's smol5 exactly: 6 passed / 3 failed / 8 ignored (5.11s, EXIT=101). Passes = self-check + zombie beyond-range (T2, phase-3 re-approach guard) + zombie LOS-gate + zombie attack-box + creeper 16 + skeleton 16. The 3 reds are designed: ENT-edge_targets-01 (T1 band acquire @24.5 — SmolMC under-acquires a valid vanilla target in (16,35], flat `d2 <= 256.0` at replication/mobs.rs:898 the `Mob.createMobAttributes` default vs zombie FOLLOW_RANGE 35; acquisition timeout 300t), ENT-edge_targets-02 (T3 pursuit retention — drops at 16, never re-engages at 20.5; second-hit timeout 220t), ENT-edge_targets-03 (wolf owner-retaliation LOS gate — MISSING-fixture mask, MobKind has no wolf, same class as CMB-edge_mobs-07 extended). Stock 8/8 green (author `edge_targets_stock1.log`, 275.30s). Backend finding verified at source: LIBRARY_VIEW_DISTANCE=2 (properties.rs:754) pins view=sim=2 chunks → tracking cap viewDistance*16=32 blocks (world/src/lib.rs:222-229); sim_tick_mobs (mobs.rs:780-824) has NO sim-distance filter (far mobs still tick/damageable) — validates T2's beyond-range row; author trap-9 `min(160,32)` has a spurious 160 term (no such cap; noted for gate-1). 0-lost: full entities namespace 98/99 baseline pass; the 1 "missing" (projectile_matrix::melee_attack_on_arrow_never_removes_it) is a stale name renamed in prior `9eccc06` → melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked (ran as the CMB-27 designed red); no edge_targets regression (additive). Files byte-identical to the validated copy; mod.rs additive (5 lines after mod edge_evt_stock) |
| 2026-12-10 | `a5763b7` + main-review formatting | Workspace CI test step | 284 | 284 | main review, isolated macOS arm64 copy, Rust 1.99.1, locked and offline. 0 failures, 13 ignored. `cargo fmt --all -- --check` and workspace Clippy with `-D warnings` passed. Workspace tests used the CI world-crate optimization and two test threads. The opt-in `vanilla-likeness` test targets compile. The entity-targeting source review remains open. |
| 2026-12-10 | `83576f5` | Full default vanilla-likeness suite | 5,939 | 12,680 | main snapshot, isolated macOS arm64 build, Rust 1.99.1. 14,649 registered, 6,741 failed, 1,969 ignored, 1,579.83 s. Four disjoint shards included the three previously omitted weather tests, all passing. Against `production-families`, 1,092 prior failures passed and five prior passes failed. See `target/vl-status/main-83576f5/` and the published test history. |
| 2026-12-10 | `61869d2` (edge_targets fix integration) + `488e7aa`/`b8c38f4` (ENT gate-3 witnesses + fmt) | edge_targets + ent_stock shards | 6 / 0 | 17 / 6 | main (coordinator), `target/vl-check`, `--test-threads=4`, logs `scratchpad/entities/edge_targets_integ_fix.log` + `ent_stock_integ.log`. edge_targets fix integration (F-1..F-13, rustfmt-reconciled against the concurrent `83576f5` CI format pass — zero rewrap-revert) reproduces the author's fix4 exactly: 6 passed / 3 failed / 8 ignored; the 3 reds are the designed defects (T1 ENT-edge_targets-01 band, T3 ENT-edge_targets-02 pursuit, wolf MobKind mask); **T5 now passes** (the fix-cycle's resolved red); the movecheck "vertical-landing defect candidate" is RESOLVED (scenario geometry — terrain-blocked move rubber-band, not a defect). ent_stock_witness (ENT gate-3, 6 stock-only `#[ignore]`d witnesses pinning committed ENT-batch contracts): SmolMC side 0 passed / 0 failed / 6 ignored by design; stock 6/6 (author `ent_stock_stock6.log`, EXIT=0, 75.55s). Both witness files rustfmt-clean after `b8c38f4`. Stock re-run (gate-3) + validator re-audit (gate-1) in flight |
| 2026-12-10 | `968c28d` (edge_targets T5 rework integration) | edge_targets shard | 6 | 17 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_targets_integ_rework.log`. 6 passed / 3 failed / 8 ignored == author fix5; the 3 reds are the designed defects (T1 ENT-edge_targets-01, T3 ENT-edge_targets-02, wolf MobKind mask); **T5 green after the rework**. The REQUIRED post-fix stock re-run (gate-3) had caught T5's stock witness failing 7/8 — root cause: vanilla ranks mob targets EYE→FEET (`NearestAttackableTargetGoal.findTarget`→`getEyeY()`; `ServerEntityGetter.getNearestEntity`→`distanceToSqr`) while SmolMC is feet→feet (`replication/mobs.rs:890-899`); rework = player-UP construction (C at base, p3 on the pedestal, nearest under both metrics). Stock **8/8** after rework (author `edge_targets_stock_fix2.log`, EXIT=0, 273.30s). Coordinator verified staging==copy + `rustfmt(staged)==main` byte-identity for all 5 .rs; N-1..N-6 doc fixes + a stale-`stock1.log` doc catch landed. gate-4 mutation re-run PENDING |
| 2026-12-10 20:42 | `a16ddb4` (edge_targets gate-4 confirm + promotion) | edge_targets shard | 6 | 17 | Doc-only (no code). gate-4 mutation re-run **confirmed** by the vl-author (`edge_targets_mut1.log`, post-rework; original preserved `edge_targets_mut1_prework.log`, 19989 B): mutant `d2 <= 256.0 → d2 <= 64.0` at `replication/mobs.rs:898`, zombie filter, `2 passed; 3 failed; 5 ignored`, EXIT=101. Coordinator verified all four verdicts against the log: **(a)** T2 `zombie_does_not_acquire_player_beyond_its_follow_range` FAILED on the mutant (killed-by — control zombie d²=72.25 > 64 never acquires, baseline-pass → mutant-fail = valid kill, §8.4); **(b)** T5 companion `zombie_cannot_melee_a_player_two_blocks_above_its_attack_box` **ok** on the mutant — the deferred analytic confirmation is now EMPIRICAL (same-plane d²=4.0 AND one-block-up d²=2.0 both ≤ 64; pedestal A's vertical silence untouched); **(c)** T4 `...cannot_see_until_los_returns` ok (non-discriminator, d²=64.0 exactly, inclusive `<=`); **(d)** main `mobs.rs` CLEAN (line 898 still `d2 <= 256.0`, matches HEAD; throwaway mutated but unmerged, `rm -rf`'d after). T1/T3 baseline-red excluded (§8.4). Throwaway freshness verified pre-run (player-UP markers ×1/×2, mutation ×1). **All four gates now carry empirical evidence** (gate-1 re-audit ACCEPT, gate-2 6/3/8 `edge_targets_integ_rework.log`, gate-3 stock 8/8 `edge_targets_stock_fix2.log`, gate-4 mut1 post-rework) → area-doc status flipped to **gate-1 validated — ACCEPT (2026-12-10)** (header L8, mutation STALENESS→GATE-4 CONFIRMED, STATUS tail). edge_persist (P1, scout row A4) authoring launched in the background (fresh vl-author, staging-only; stock-first — SmolMC has no mob persistence, `world_save/` = item_section + level_rules only) |
| 2026-12-10 23:24 | `a709b0a` (edge_fish2 integrated) | edge_fish2 shard | 3 | 20 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_fish2_integ.log` (lock+memory-gated 59955/681M). 20 registered (4 new test files edge_fish2_{support,limit,loot,enchant} + mod.rs append-only 4 mods alphabetized + area doc). gate-2 **3 passed / 7 failed / 10 ignored EXIT=101 27.84s**, compile CLEAN — reproduces author smol_final2 exactly; the 3 passes are the limit tests, the 7 reds are ENT-edge_fish2-01 clean bounded DATA_BITTING defect reports (6 @ edge_fish2_support.rs:397 + 1 @ edge_drops_support.rs:258). All four gates empirical: gate-1 fresh non-author validator ACCEPT (8 areas re-derived from unz/), gate-3 stock 10/10 (stock4 EXIT=0 451.72s) + limit exact-match 3/3 (stock5), gate-4 mutation 3/3 killed full specificity (mutA never-retrieve / mutB no-despawn / mutC held_rod; restores RESTORED-CMP-OK, production pristine). Author delivered un-fmt'd; coordinator rustfmt --edition 2024 (1.11.0) with rustfmt(staged)==main byte-identity verified (formatting-only). gate-1 doc findings F-1/F-2/F-3 + 3 sibling doc claims routed to author DOC-ONLY, delivered + verified doc-only (diff -u: 0 changed lines outside ///). Area-doc status flipped to gate-1 validated — ACCEPT. Defects: ENT-edge_fish2-01 MISSING bite/loot machine (fishing_hook_meta syncs index 8 only, never index 9), -02 bobber rests above water (INVESTIGATE), -03 /item replace target-arg (worked around via /give). Bobber limit RESOLVED: 1 hook/angler via Player.fishing, second use retrieves (FishingRodItem.use:27-48), no vanilla global cap. EXPAND mode — no production edits. 9 unpushed local commits |
| 2026-12-10 23:45 | `e1b66be` (edge_persist integrated) | edge_persist shard | 1 | 12 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_persist_integ.log` (lock+memory-gated 61038/681M). 12 registered (3 new test files edge_persist_{support,smolmc,stock}.rs + mod.rs append-only 3 mods alphabetized after edge_fish2's + area doc). gate-2 **1 passed / 1 failed / 10 ignored EXIT=101 2.11s**, compile CLEAN — reproduces author smol3: control `rig_control_placed_block_persists...` PASS (restart mechanism works), cow red `cow_persists...` FAIL at edge_persist_support.rs:283 = ENT-edge_persist-01 clean MISSING defect (valid control/red differential isolates the defect to mob persistence). All four gates empirical: gate-1 fresh non-author validator ACCEPT (9 areas re-derived from unz/ incl. KEY checks: control genuinely exercises restart via real APIs Server::start_with_save/WorldSave::checkpoint/Server::shutdown; S7 snapTo fix toward-vanilla with live stock proof), gate-3 stock 10/10 (stock3 EXIT=0 86.96s), gate-4 mutation 3/3 killed at intended assertions (M1 health@113 / M2 wither-cadence@999 / M3 wolf-owner@555; staged stock.rs cmp-IDENTICAL to .pristine, no residue). Author delivered un-fmt'd; coordinator rustfmt --edition 2024 with rustfmt(staged)==main byte-identity verified. Defect: ENT-edge_persist-01 MISSING — SmolMC has no mob persistence (world_save/ = item_section + level_rules only; vanilla saves via EntityStorage + reloads via EntityType.loadEntityRecursive). Two NON-BLOCKING polish observations (validator: no fixes required before integration): O-1 doc-comment citation line-drift ±1-4 (routed to author DOC-ONLY follow-up), O-2 control's trivially-true window_ticks assert (harmless). Area-doc status flipped to gate-1 validated — ACCEPT. EXPAND mode — no production edits. 11 unpushed local commits |
| 2026-12-11 00:20 | `5f1dafa` (edge_persist O-1 polish) | edge_persist shard (doc-only) | 0 | 12 | main (coordinator). O-1 citation-drift polish, DOC-ONLY, no test-run needed by construction (comment text). Author-delivered over two rounds, coordinator-verified: 3 .rs files — every changed line is `///`/`//!` (git diff 16/16 doc-comment lines; assert counts 1/6/56 + line counts 446/145/1105 unchanged vs `e1b66be`; `rustfmt(staged)==main` byte-identity verified) — citations corrected to `Entity.java:2261` (UUID save) / `:2348-2351` (restore) / `:2381-2383` (repositionEntityAfterLoad), `TamableAnimal.java:43` (DATA_OWNERUUID_ID; `:42`=DATA_FLAGS_ID kept), `EffectCommands.java:63-64` (5-arg hideParticles form; `:93-94` kept). All corrected citations independently re-verified against `unz/` by the coordinator. Area doc = 3 TARGETED edits (Q4 + coverage-table owner/glowing rows) preserving the committed STATUS flip (`38c5c73`) byte-identical + intro line 8 identical; zero drifted citations remain (grep across all 4 files). Author's Fix-2 (S9 PATH citation — a `.rs` line) correctly STOPPED-and-REPORTED under the no-.rs-touch constraint; coordinator DROPPED it (S9 carries no drift — optional polish). edge_persist FULLY CLOSED. edge_proj (fireball family) author launched. 13 unpushed local commits |
| 2026-12-11 03:25 | `84a55b7` (edge_conv integrated) | edge_conv shard | 0 | 14 | main (coordinator), `target/vl-check`, `--test-threads=4`, log `scratchpad/entities/edge_conv_integ.log` (lock+memory-gated, trap-released). 14 registered (2 new test files edge_conv_{support,smolmc→scenarios}.rs + mod.rs additive new block after edge_persist_support, purely +3 lines rustfmt-stable + area doc). gate-2 **0 passed / 7 failed / 7 ignored EXIT=101 1.75s**, compile CLEAN — reproduces author run 5 exactly and BINDS the run logs to the polished/integrated bytes (the validator's process note). All 7 SmolMC reds fail at their intended setup-masked preconditions: slime→`edge_drops_support.rs:193` (`commands.summon.failed`, slime not a MobKind), passenger-reboard→`edge_breed_support.rs:220` (no cow AddEntity, Passengers NBT dropped), zombie-pool→`edge_conv_scenarios.rs:574` (0 method-3 team packets, Team NBT dropped), + pig-flag-battery/baby-villager→witch/mooshroom-boat/leashed-pig; the 7 `stock_*` witnesses correctly `ignored`. All four gates empirical: gate-1 fresh non-author validator ACCEPT (blocking EMPTY; 9 areas + S2 corrected-contract determinism + index-16/17 sentinel safety + weakness-particle FF 48 4D 48 bytes + expiry hazard re-derived from `unz/`) + targeted re-review PASS after TWO DOC-ONLY polish rounds (F1–F9, then the F7 residual re-basing the deltaMovement/onGround NOT-covered reason on the AddEntity-`vel` wire surface + expected-value/damping problem) — both coordinator-verified chain-exact (reverse-apply→old-SHA match: support da33d579, scenarios 227bafa4, doc b69c50a5→de222aa2) and doc-only (assert-macro lines 65=65 byte-identical); gate-3 stock 7/7 rc=0 117.96s (run 5); gate-4 mutation run 2 KILL (rc=101, `Got [(0, "potion")]`) on the S2 contract-volatile line (author throwaway clone, validator-reviewed; mutated assert byte-identical post-polish; run 1's surviving mutant exposed the original non-determinism → contract fix). Defects ENT-edge_conv-01..07 (all MISSING, all setup-masked: `/summon` drops mob NBT + villager/slime/mooshroom/oak_boat not MobKinds + no `/ride` + no lead-use; stock witnesses carry the contract). 30-row copy-rule matrix (18 covered stock-verified + 12 source-traced not-covered); 16 traps. Area-doc STATUS flipped to gate-1 validated — ACCEPT in the bookkeeping commit (per the edge_persist e1b66be→38c5c73 sequencing). Minor process note: the gate-2 invocation's memused.sh path was wrong (memused not re-verified that run; swap checked 673<2000, memory independently known fine at 59059; run completed cleanly). EXPAND mode — no production edits. edge_proj (fireball family) delivered + gate-1 validator launched. 14 unpushed local commits |
