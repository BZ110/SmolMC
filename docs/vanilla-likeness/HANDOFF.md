# vanilla-likeness HANDOFF (resume here)

## SURVIVAL CAMPAIGN CLOSED — hunger_gaps + attribute cluster + F1b, 2026-12-23

The Survival-area parity expansion ran end to end in IMPLEMENT mode
(user-authorized production fixes), all slices pushed:

- **SUR-08** S3-air/S3-fall slice (2026-12-22, earlier cycle).
- **SUR-09** hunger_gaps Group A — SetVitals arming (`11cfb00`; validator
  ACCEPT zero residuals, mutations 7/7).
- **SUR-10** attribute G-A (`6289520`; shard 384P/13F zero new reds,
  mutations 5/5).
- **SUR-11** Group B persistence + join arming + SMOLWS09 additive save gate
  (`7a2030c`; validator ACCEPT A-H; `check_world_save.py` EXIT=0; mutations
  httl1w1h/94ksq_xc killed, w7ednni2 recorded survival — `arm_food_tick`
  internal guard).
- **SUR-12** attribute G-B/G-C — duration resync + vanilla-order mining
  (`b16df95`; validator ACCEPT-with-items, P1 closed; mutations wtaobtvg/
  6tme9vya/c5srffqp killed, tyfnvrs6 recorded survival — L2 k-window).
- **SUR-13** F1b — suppress pre-damage move-path food sync; starvation
  ordering (`c1ebf9b`; validator ACCEPT-with-items, items closed; mutations
  5d1ziols/psfgk46j/povhlvqh + M5 re-run w3lp1qvq killed; area gate
  389P/10F zero new reds).
- **SUR-14** suspicious stew component ty-55 + eat-branch application
  (`65a8d6b`; validator ACCEPT-with-items, all 3 items closed; mutations 4/4
  8bsn6wy1/5a4urcnk/38telrlo/82xbb6h3; components 37/37).
- **SUR-15** hunger_gaps Group C — creative eating + non-survival SetHealth
  wire (`802db05`; validator ACCEPT + reconstruction re-audit ACCEPT;
  mutations 4/4 82ijqebm/x7ekm87g/39o8yphq/kqpijde2 incl. amendment
  non-vacuity; eating 71/71).

SUR-07 stays PARTIAL (sub-gaps 1/3/4 fixed via SUR-09/11/14; remainder
recorded in `areas/survival.md`).

**Validator firewall closure**: the creative-row row-558 assertion amendment
(`slot.is_empty()` → `("bread", 1)` — vanilla creative does NOT consume;
`ItemStack.consume` `hasInfiniteMaterials` gate, Player.java:1282-1284
instabuild) carries its unz citation chain + exact post-fix stream provenance
in the SUR-15 area row.

**Disaster recovery**: an external /tmp wipe destroyed all author copies
mid-campaign. SUR-13's chain control row was lost pre-compaction; it was
re-authored fresh (unz-grounded, first-run green, firewall clean), re-killed
under M5 (w3lp1qvq), and passed a fresh scoped validator audit (ACCEPT, no
items) pinned to the audited bytes.

**Stock differential**: N/A for the survival vitals/effects slices —
`fixture_vitals` is SmolMC-control-plane only (survival.md control-plane
note); recorded per AGENT_DEBRIEF §8 instead of per-row.

**Residuals / follow-ups (no authorization claimed)**:
- Recorded earlier: L1 hidden-upgrade ambient flag; L2 optional
  stage-progression row; regen-timer continuation on rejoin; F4/F5 latent;
  SUR-10 join full-sync + equipment-change emission.
- Adventure-mode eating gap (SUR-15 validator item 3, pre-existing): vanilla
  `isSurvival` includes ADVENTURE (GameType.java:95-97); SmolMC crafting-off +
  adventure blocks eating.
- L4 harness flakes (recorded, never amended into production claims):
  `air::air_regenerates_four_per_tick`, `food::exhaustion_is_capped_at_40`
  (green exact-rerun on identical bytes, test-gtmw_0h1).
- Expected-survival mutants recorded as sensitivity gaps: w7ednni2, tyfnvrs6
  (above); stew bound mutants closed by the SUR-14 unit tests.
- Survival sweep residual reds (inherited set): resistance, levitation
  fly-kick, damage_taken PVP, fall::absorption.

**Full-suite gate**: integrated-tree run (`vanilla_likeness::`, single-
threaded, HEAD `c1ebf9b`) reached 12,829/16,310 (78.7%) before the 4-hour
runner cap (SIGTERM; log `close-fullsuite/full-vl.log`; an earlier unfiltered
attempt was aborted for scope error — `full-ABORTED-unfiltered.log`).
Coverage included every campaign-adjacent area: **survival 399 tests → 4
reds = exactly the inherited residual set** (resistance, levitation fly-kick,
damage_taken PVP, fall::absorption; both L4 flakes — air regen + food cap —
green); protocol 257 → 64 reds, all registered families (BUN bundle = open
ID, JOIN-04 policy red, differential, air_effects) — no SetHealth/component
regressions; combat 5 reds = respawn-edge family, unrelated to campaign
hunks. The bulk (2,501 crafting + 1,955 blocks + 908 entities + 288 items +
157 world reds) is at inherited defect-report scale — blocks/crafting
matrices dominate; the lane's same-era full run is the cross-check.
Uncovered gap: world-family tail (no code shared with the campaign slices).
**Verdict: zero new reds attributable to SUR-08..SUR-15.**

## PROTOCOL DEFECT-REMEDIATION CAMPAIGN CLOSED — 37/44 fixed, 2026-12-24

The 44 protocol defect IDs recorded by the oracle wave (waves 1–5,
2026-12-20/21) are triaged end to end. Production-fix batches (all pushed):
CONN-01–03 `46e7440` (s107), shared play fault path `bc3e587` (s108, PLY-01/02
+ ADV-01/SBA-02 decode-fault class), DIR-01/02+PAF-01 `29c7037` (s109),
SBA-01/SBI-01/02/SBP-01 `4383dc5` (s110), HRT-01 `f3865fb` (s113), SBC-01/02
`53a5968` (s115), SGC-01+D6-01 `e5e30ea` (s116), CFG-01–04 `0ae6c5b` (s118),
JOIN-01–05 `627eb47` (s119), SGN-01–03 `8c75054`+`8f56a71` (s120), LGO-01–06+
GMD-01/02 `87a946f` (s121), CUR-01 + review finding S-1 `427de04`+`6f2463d`
(s122). Ledger deltas in `areas/protocol.md`.

**Status: 37/44 fixed; 7 open; 1 policy split.** JOIN-04 splits — container
stateId half fixed (revision starts at 1); empty-inventory half stays red by
decision (M3 combat starter kit is accepted POLICY). The 7 open IDs —
BOK-01–03, MAP-01, BUN-01–02, SP-01 — are MISSING-class subsystem gaps
(book emitter + edit handler, map subsystem + 0x34 stream, bundle delimiter
framing + components ty-52 arm, saved live position), carrying 17 registered
red defect-report tests (stock-verified; unchanged red at s121/s122 full
runs). They are feature-scale implementations, NOT campaign overruns; a
follow-up wave needs explicit authorization.

**s122 evidence (final batch):** window-0 RemoteView mirror faithful to
`RemoteSlot`/`HashedStack` (PLACEHOLDER/Synced/Predicted + match promotion),
prediction capture from `changedSlots`/`carriedItem`, per-packet-stateId
diff-gated 0x14/0x62 with revision rewind, fullResyncNeeded fallback,
grid-aware `personal_view`; wall-sign slot derivation
`FACING.toYRot()` + wall-shape centres (`Block.boxZ` 5-arg overload
`(sizeX, minY, maxY, minZ, maxZ)` — delegation proof `Block.java:200-210`).
Gates: packet_cursor 8/8 (baseline 8 red), sign 12/12, items::sync 4 flipped
green, crafting parity 2501, units 16/16 + protocol-777 37/37. Mutations
KILLED: S-1 north-arm (`mutation-7pbku21e`), cursor-diff removal
(`mutation-diuggao7`), centre-discriminating wall-sign (`mutation-yegvn1y4`).
Fresh validator (automated review, not independent human review) ACCEPTED
both rows after re-audit: its F-S1 centre-table REJECT was withdrawn — the
reviewer mis-substituted the `Block.boxZ` argument order (proved by the
4-arg overload's Y-range delegation); residuals F-C1/F-C2/F-C3 + test
doc-block recorded in `areas/protocol.md`.

**Full suite at `427de04`:** 7329 passed / 6091 failed / 2669 ignored vs
s121 baseline 6102 failed. Name-level diff: −12 expected flips (8 packet_cursor
+ 4 items::sync), −1 statistical flake green (`looting_iii_cow`), +2
pre-existing flakes (husk daylight-burn boundary: 3/6 red at baseline vs 5/6
at s122, n=6 each — pre-existing; `gamerule_mob_drops…cow_loot` passes in
isolation — load flake). ZERO true regressions. CI: fmt + lint GREEN at
`6f2463d`; the test stage is systemically cancelled by the pre-existing
15-min `timeout-minutes` in ci.yml (no-touch). Hygiene rule learned: never
put literal agent-session ids in tracked docs (`check_repo_hygiene.py`).

**Unledgered observations for later waves:** LOGIN_SECONDS 15s vs 30s; six
trailing-reason play ids; no 0x6e CloseContainer emitter (window-0 mirror is
click-triggered, not per-tick `broadcastChanges`); dead-player click branch;
per-menu stateId backlog (chest window shares the player revision); arrow-test
order flake (`full_draw_arrow_hits`); husk daylight flake (above).

## PROTOCOL CAMPAIGN FULLY CLOSED — 24 slices through PAF-01, 2026-12-21

Closing full-suite run (16,270 registered): **6950 passed / 6439 failed /
2666 ignored**; protocol area carries 200 defect-reds (red = defect report,
never weakened). All gates per slice: fresh non-author validator (automated
review; NOT independent human review) → SmolMC shard → stock 26.3
differential → mutation/negative control. Committed-tree shards verified
per slice; evidence in `.agent-state/agent/runs/`.

Slices (all pushed): hurt `467473a`, cursor `9a67324`, config `0c9ce33`,
playentry `a594833`, sign `91f3045`, preplay `99aa340`, gamemode `d22c83b`,
book `da1f7ac`, map `1e23372`, bundle `4e56c0e`, sb-abilities `9ab0265`,
sb-ignore `6205597`, hostname `e6fe95d`, saved-position `462398d`, SB-ping
`c793e08`, itemframe `a99284c`, SBI-02 `a068ee4`, cookie `9ca5ffe`,
hurt-F6 `1a14192`, adv-mode `c8ef6e9`, signed-cmd `e51180c`, D6 non-arena
`506bcc3`, dir-wrap `5e30107`, PAF `8a31400`. Defect ledger: JOIN-01–05,
CONN-01–03, CUR-01, CFG-01–04, PLY-01–02, SGN-01–03, LGO-01–06, GMD-01–02,
BOK-01–03, MAP-01, BUN-01–02, SBA-01–02, SBI-01–02, SP-01, SBP-01,
SBC-01–02, HRT-01, ADV-01, SGC-01, D6-01, DIR-01–02, PAF-01
(`docs/vanilla-likeness/DEFECTS.md` + `areas/protocol.md` wave notes).

ONE authorized shared-harness change (suite-owner; additive-only,
re-reviewed first-class both rounds): `harness::Server::start_nonarena()`
(D6 — opt-in non-arena start mirroring the shipped default; existing paths
provably unchanged via pure code move + regression guards). Notable
discoveries: H1 non-arena reachability PROVEN via shipped binary; 0x22
act-list asymmetry; Direction WRAP (floorMod) vs `bounded` reject;
`InteractionHand` ZERO strategy; 0x29 face wrap with TWO recipient paths
(`destroyBlockProgress` excludes actor BUT `ServerPlayerGameMode.tick():151`
levelEvent broadcast INCLUDES it → positive single-client wrapped-value
proof via `Cb::LevelEvent{data: residue}`).

Queued follow-ups (out of test-only scope, recorded): R5 debugconfig hold
(0x10; `s.console` permission unverified); 0x02/0x19 positive op-tag-query
rows (op fixture + R5 permission question); 3 INFRA reds (chest/furnace/
hopper `edit_terrain: FeatureDisabled` harness gap); 0x42 held-item hand
rows; mutation rerun triggers (0x37/0x38 + 0x08 implementation slices).

## ENTITIES CAMPAIGN FULLY CLOSED — OP-14B integrated, 2026-12-20

Committed `5b11a3b` — local, NOT pushed. OP-14B ride-lane residual
refresh: 7 comment-only edits; validator ACCEPT_WITH_RESIDUALS (auto-
mated non-author review; NOT independent human review). Q1 ADJUDICATED:
all 12 x≥32 setblock rows = **INFRA** (fixture-world template bound
ImportBounds x∈[−32,31], `submit` editable gate blocks.rs:385-386; NOT
production defect; same 12 pass 12/12 stock) — remedy (enlarge fixture
world / move coords) queued as infra follow-up. 35 reds = 7 kind-absent
+ 12 INFRA + 16 mechanic-gap (production candidates); GREEN ride_command
non-vacuous; mutation KILL. Zero flips. R1 doc fold applied+disclosed.

**CAMPAIGN TOTAL (all local, NOT pushed):** unmask U1–U12 + remainder
(~90 rows, 7 GREEN parity, ~23 re-masks, ~60 defect-reds carrying
contracts) + final re-inventory COMPLETE (no testable gaps) + bookkeeping
R6/R7/R8 + OP-14A (wolf DISCREPANCY, breed ×2 MISSING, J25 GREEN) +
OP-14B (ride INFRA). Queued follow-ups (out of test-only scope): 12-row
INFRA remediation; R3 combat-lane stale comment; dragon_fireball mask-
pass observation; wither hazards; EV6/G4/W6 witness stability; W4
unblock; summon-NBT row; A8 split; burns_in_daylight vindicator;
PersistenceRequired row.

## OP-14A residual refresh integrated (wolf/breed/proj3), 2026-12-20

Committed `d3ae85e` — local, NOT pushed. 3 stale-premise rows executed:
R1 wolf **DISCREPANCY** (retaliation LOS at bite not acquisition — combat-
lane candidate), R2a/R2b breed_transform **MISSING** ×2 (no lightning
conversion; bolt cannot damage mobs — strike scan members-only), R5 J25
llama-spit **GREEN parity** (renamed flight-law row; mutation K1 kill).
Validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review); stock 4/4; Finding-1/2 folds applied +
disclosed. Gate-2 reproduced (shard-xs72ssct/1orme7nl/i2sictde). Next:
OP-14B validator verdict → integrate → final campaign closure.

## Final entities re-inventory: COMPLETE — no remaining testable gaps, 2026-12-20

Scout verdict (automated source cartography): **RE-INVENTORY COMPLETE —
no remaining reasonably-testable gaps.** All 39 rostered kinds covered by
live law rows / campaign defect-reds / stock-witness contracts / traced
exclusions after combat-lane dedup. (C) TRUE GAPS: NONE (4 candidates
eliminated by dedup). Persisted `.agent-state/REINVENTORY_FINAL_MEMO.md`.
Residual queue R1–R8 logged (stale-premise refresh; NOT law gaps): R1
(edge_targets_wolf stale "no wolf" — UNADJUDICATED, OP-14), R2/R4/R5
(execution-class premise refresh → OP-14 dual-flip), R3/R6/R7/R8
(comment/bookkeeping → next pass). OP-14 residual-refresh wave launched
(capacity 2/4). Unmask campaign U1–U12 + remainder remains CLOSED and
integrated (all local, NOT pushed).

## Unmask U12 (patrol) integrated + unmask campaign COMPLETE, 2026-12-20

Committed `71177d5` — local, NOT pushed. FINAL WAVE: premise
overturned — 0 unmasked, 8 re-masked (every row summons pillager —
absent from every surface; vindicator/evoker additions don't unmask;
patrol NBT unparsed; worldgen claims verified TRUE). Validator
ACCEPT_WITH_RESIDUALS (automated non-author review; NOT independent
human review); F1 witch-overclaim fold applied (captain header + area
doc), smolmc FINAL gate re-run on corrected bytes (shard-23ajxpcd
0/8/8), stock doc-only drift recorded per validator alternative. Memo
candidate #13 CLOSED. ALL 13 UNMASK WAVES + REMAINDER NOW INTEGRATED.
Remaining: final source-backed re-inventory (completion criterion).

## Unmask U10 (wither) integrated, 2026-12-20

Committed `be1d80c` — local, NOT pushed. 11 rows: 3 ritual re-masks
(ENT-edge_wither-01 — surface verified truly absent) + 7 MISSING defect
reds (boss-bar producer, volley AI, effect-target, destruction, nether
star, XP) + row 9 FINAL LABEL MISSING (rotation snap-to-state surface
absent — parent adopts validator ruling). Validator ACCEPT_WITH_RESIDUALS
(automated non-author review; NOT independent human review); F1/F2 doc
folds applied (comment-only, validator-authorized). Stock proven on base
AND FINAL bytes (11/11 each); gate-2 reproduced (shard-co_kwfca 0/11/11).
Hazards carried: HashMap-order 250-damage targeting, kill_wither
.multiple fallback, EASY latent trap, damage-type-id wire 35 vs registry
9. Next: U12 (patrol) validator — author delivered 0 unmasked / 8 re-
masked (pillager premise overturned).

## Unmask U8 (shulker/guardian) integrated, 2026-12-20

Committed `ff28896` — local, NOT pushed. 10 MISSING defect reds (no
synched 16/17/18, no peek AI/immunity, no ambient engine, no elder
loot/cadence, no shulker loot) + J24 mask-restored (vacuous pass was a
stale-mask artifact). S5 PARENT RULING: DISCREPANCY (mob-branch kill
never builds a victim list → multiple[1] vs count-keyed single;
cross-ref U11 D-U11-3). Validator ACCEPT_WITH_RESIDUALS (automated
non-author review; NOT independent human review). Follow-ups filed:
J25/J23 stale premises (projl-lane cleanup), G4 epsilon/tautology,
kill_all key-only check + loot2 stale notes (suite-owner), G4 ENV label.
Gate-2 reproduced (shard-ca3b7xse + test-1atc3d3f + test-lwsi6yi6).

## Unmask U11 (ender_dragon) integrated, 2026-12-20

Committed `e15472b` — local, NOT pushed. FIRST wave with GREEN parity
mass: 5 GREEN (pairing 200.0 idx-9, non-player-ignored, body-scaling
174.0 formula-discriminating, zero-damage invuln, no-boss-bar) + 5
defect reds (D-U11-3 kill DISCREPANCY confirmed — reply multiple[1] vs
single + hurt_mob→EE3 vs vanilla kill bypassing die(); D-U11-4
effect-give MISSING — select() player-only; D-U11-1/2/5 phase/sitting +
checkCrystals MISSING) + 3 re-masks (far-cell tracking window ×2,
EN_CRYSTAL control-API gap). Validator ACCEPT_WITH_RESIDUALS (P3 only;
automated non-author review; NOT independent human review); zero-body-
change verified; stock-first 13/13 (W6 ATT1 ENV stranded-orb trap 7,
ATT2 passed); flips zero pass→fail; gate-2 reproduced (shard-f1rai1i1
5/8/13). Next: U8 integration (validator ACCEPT_WITH_RESIDUALS, rulings
recorded) → U10 verdict → U12 patrol → final re-inventory.

## Unmask U9 (warden) integrated, 2026-12-20

Committed `be93a83` — local, NOT pushed. 6 rows: ALL MISSING defect reds
(vibration/anger-ladder-16/darkness/melee-impact/dig/shrieker absent —
sonic-boom overlap ruled out by validator). Emergent mask self-lifted
with zero test-body change (warden.rs content-identical). Validator
ACCEPT (automated non-author review; NOT independent human review);
six laws independently re-derived from unz/; index-16 chain confirmed.
Stock-first 6/6; gate-2 reproduced (shard-co5qvq4t 0/6/6). Creaking mask
stands (absent). Next: U8 (shulker/guardian) + U10 (wither) authors in
flight → U11 dragon → U12 patrol → final re-inventory.

## Unmask U7 (equine) integrated, 2026-12-20

Committed `9ecc6bd` — local, NOT pushed. 11 rows: 8 re-masks (U2 ruling —
taming/saddle/flags/eating/attribute/caravan fixture mechanisms, all
validator-confirmed absent) + L3/L4 GENUINE defect reds (no llama spit
retaliation; player-owner projectile damage broken — Owner UUID resolved
only against mobs.entities, vanilla resolves ANY entity) + L5 GREEN
(non-vacuous ownerless-spit parity). Validator ACCEPT_WITH_RESIDUALS
(automated non-author review; NOT independent human review); F1-F3
discharged at integration (4-file-only hash-verified copy — stale
non-equine base NOT rsynced). Stock 11/11; gate-2 reproduced (shard-
k84ubt4e + shard-mba09sa3 = 1/10 exact). Next: U8 shulker/guardian →
warden/wither/dragon/patrol (mechanics-gap risk) → final re-inventory.

## Unmask U6 (axolotl) integrated, 2026-12-20

Committed `39bdb2b` — local, NOT pushed. 8 rows: 6 MISSING defect reds
(air never wire-synced — index 1 absent from pairing; no rehydrate; no
play-dead (lattice bound is the helper's own miss-bound, deterministic);
no Bucketable) + A7/A8 re-masks (FromBucket NBT dropped — U2 ruling;
tadpole absent — Ruling C). Comment/doc-only (assert parity 59/59 + 5/5).
Validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review; blocking set EMPTY): air-wire classification
MISSING confirmed (dry-out damage is a different observable); A4/A5
lattice mechanism explained. Stock-first 8/8 (F-2 provenance accepted);
flips none; gate-2 reproduced (shard-inonmfuu 0/8/8). F-1 fold (frog
count 4). Backlog: summon-NBT row candidate (Q-1), A8 axolotl-only split
(Q-3). Next: U7 (equine) validator in flight → integrate → U8+ → final
re-inventory.

## Unmask U5 (blaze) integrated, 2026-12-20

Committed `af1b120` — local, NOT pushed. 8 rows: 7 MISSING defect reds
(S1 Silent-NBT surface absent — parent ruling upheld; S2 charge, S3
melee, S4 hover, S6 water, S7 XP/loot, S8 ambient — all absent) + S5
setup-mask ENT-edge_blaze-01 (OP_FALL 60-block setup > 48-block tracking
window @ view_distance=3; stock view-distance=10 carries contract;
ChunkMap.java:1605-1614 cross-check). Validator ACCEPT (automated
non-author review; NOT independent human review); wire index 16 re-derived
(S2 observes it live); zero assertion change proven (45/45 + 11/11);
stock-first 8/8 + FINAL re-run 8/8; gate-2 reproduced (shard-fuq5n238).
R1 doc fold (trap-3 bound). Ledger: tracking-chunk divergence deduped to
edge_sync2_rows; PersistenceRequired future-row candidate. Next: U6
(axolotl) validator in flight → U7 (equine) author in flight → U8+ →
final re-inventory.

## Unmask U4 (witch) integrated, 2026-12-20

Committed `ddcbbfd` — local, NOT pushed. First unmasked GREEN parity (W1
strict set-equality pairing, non-vacuity confirmed) + 3 MISSING defect
reds (U4-D1/D3 `/damage` name-selector surface absent — U1 AS-01
precedent label; U4-D2 witch ranged AI absent) + 2 re-masks (W4 pillager
absent; W6 Fire-NBT dropped → vacuous window; U2 ruling). Validator
ACCEPT (automated non-author review; NOT independent human review); zero
assertion change proven (44 lines both versions). Stock-first 6/6 +
W4/W6 final re-runs. Gate-2 reproduced (shard-rdhevsvi: 2/5/6 rc=101,
overlay hashes = candidate). Follow-up queued: W4 combined unblock
(pillager roster + /damage name selector). Next: U5 (blaze) + U6
(axolotl) authors in flight → validators → U7+ → final re-inventory.

## Unmask U3 (bee) integrated, 2026-12-20

Committed `d2a355e` — local, NOT pushed. 3 rows unmasked (emergent mask,
zero test-body change): 2 MISSING (anger idx-19 has NO wire path; NBT
tags unparsed) + 1 DISCREPANCY (stinger surface hardcodes constant 1 —
vanilla accumulates Bee.java:242; LEG-1 passes coincidentally, LEG-2
discriminates). Validator ACCEPT (automated non-author review; NOT
independent human review); wire indices re-derived via ClassTreeIdRegistry
declaration order (Animal extends AgeableMob → 18/19 confirmed). Stock-
first 3/3; gate-2 reproduced (shard-415bq_g2 exact totals). Next: U4
(witch) author in flight → U5 (blaze) next → U6+ → final re-inventory.

## Remainder cluster (mannequin/cushion/ominous/happyghast) integrated, 2026-12-20

Committed `e496eac` — local, NOT pushed. 15 dual! rows + 15 stock
witnesses + self-check; uniform ENT-edge_remn-01 (39-kind roster).
Validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review): all rows re-derived; DISCLOSED HARNESS PATCH
INCLUDED (packets.rs +3 meta-decode arms: HUMANOID_ARM varint,
RESOLVABLE_PROFILE canonical string — defensive, no shipped row pairs
idx-17 — cushion/color VarInt; strictly additive proven, VILLAGER_DATA
precedent). Laws incl. omin N−36 sound timing, mann sword-kill 7.0
ladder zero-orbs, cush attack-break zero-DamageEvents, HG STAYS_STILL
removePassenger flip (R-D1 memo supersession). Gate-3 15/15, gate-4 4/4;
F-1..F-3 folds doc-only; gate-2 reproduced on integrated bytes
(shard-gp_q1e37/hpa73lc_/int2ve87/ay0w1lil). Next: U3 (bee) validator
in flight → integrate; then U4+ (witch/blaze/axolotl/equine/…) → final
source-backed re-inventory.

## Unmask U2 (evoker/vindicator) integrated, 2026-12-20

Committed `8454f07` — local, NOT pushed. BARE_R8 relocation discharged
(8.0 < FOLLOW_RANGE 12.0; assertions byte-identical). EV1/EV2/EV4
RE-MASKED via new `require_vex_surface` (setup blocked at absent vex —
mask territory); EV7/EV8 family mask corrected (39-kind roster). 6 genuine
MISSING defect reds: U2-EV-SPELL (no evoker spell AI), U2-VIND-AI (no
vindicator attack AI), U2-DAMAGE-UUID-BY (`/damage <uuid> by` rejected).
Validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review); zero assertion change proven (54/54 assert
counts); stock-first 9/9 (EV6 stroll-drift flake bounded). Gate-2
reproduced on integrated bytes (shard-p7jv_1qy/wpjin50_/lmykizpq).
Follow-up filed: burns_in_daylight() vindicator inclusion vs unz tag
exclusion (pre-existing production deviation). Next: remainder integration
(pending validator + harness-patch adjudication), U3 (bee) author in
flight, then U4+ → final source-backed re-inventory.

## Unmask U1 (armor_stand + iron_golem) integrated, 2026-12-20

Committed `f63fd34` — local, NOT pushed. First UNMASK-wave of the expanded
cluster: the 39-kind roster made the armor_stand/iron_golem summon surfaces
LIVE; the masks were EMERGENT (shared summon-helper `ok()` — zero test-body
change), so all 7 rows ran real assertions: **0 green parity / 7 defect
reds, all MISSING** (AS-01 ×4 selector player-only; AS-02 ×1 fire-only
no-gravity, marker leg vacuous; IG-01/02 ×2 golem crackiness absent).
Validator ACCEPT (automated non-author review; NOT independent human
review) with R1-R6 residuals folded comment-only (cite refresh to 89feb69,
R2/R3 doc fixes). Gate-2 reproduced on integrated bytes (shard-vtvesmwu +
shard-92bn1k3p); snow×4/copper×1 golem legs stay masked (roster absence).
Next: U2 = OP-3 evoker EV1-EV6+EV2b + vindicator R8/R9a gated by BARE_R8
relocation, then U3+ (OP-4..OP-13) → final source-backed re-inventory.

## edge_tax_projl_* (projectile + AreaEffectCloud) integrated, 2026-12-19

Based on `841f1f0` (main had moved through the combat lane), committed
`98f61de` (tests; checkpoints now) — local, NOT pushed. **Gate-1 fresh
validator ACCEPT_WITH_RESIDUALS → bounded re-audit ACCEPT (automated
non-author review; NOT independent human review)**; R4 tautological X1
pair-assertion strengthened (rows[0]==rows[1], stock re-run green) before
integration — proper review-before-integrate order this wave. 17 registered
= self-check + 12 stock witnesses + 4 dual smolmc sides. C1 radius ladder
f32-pinned (4 kept rows T+20..T+23, discard T+24, validator bit-exact
confirm); C2 particle idx-10 ×2 kind 28 [255,56,93,198]; T1 in-ground +
embed+1200 despawn; T2 loyalty Byte(3)×2 / foil absent; S1 glow ladder
(D9 own-connection observability); X1 shatter/orb laws. Gate-2 reproduced
on integrated bytes (shard-pdjon7wk): C1/C2 masked ENT-edge_projl-01 +
T2/X1 defect reports (PROJL-D1 grounding law missing — surface exists;
PROJL-D2 no bottle-orb surface), both reproduce over combat-lane
loyalty-trident work. Gate-3 12/12 threads=1 + persist2 dedup re-exec;
gate-4 4/4 KILLED. D-ledger D1-D13 (ItemStack reference-identity pairing,
ItemEnchantments plain-map codec, start_paused macro trap, tick-step stamp
smear, Q2 AEC syntax). Next: remainder cluster author IN FLIGHT (mannequin/
cushion/ominous/happy_ghast rest, disclosed harness patch pending parent
adjudication), then final source-backed re-inventory.

## edge_tax_phgh_* (phantom + ghast) integrated, 2026-12-19

Based on `666291e`, committed `725da6f` (tests) + `5d41364` (validator
fold; checkpoints now) — local, NOT pushed. **Gate-1 fresh validator
ACCEPT_WITH_RESIDUALS (automated non-author review; NOT independent human
review)**: all 9 law rows + 4 probes re-derive from `unz/`. Ghost
charge-cadence 1015@T+9 / 1016+fireball@T+19 / re-fire +60 (tolerant
keep_ghast fixture — stock @e intermittently misses a living ghast,
plain ~40% / tolerant ~17%, loud-failing retry-stable residual);
phantom size-NBT idx-16 INT clamp [0,64] + attack 6+size; swoop strike
(vol 10.0, levelEvent 1039, creative rejection, midnight pin); burn-daylight
(P3-verified feasible); cat fear (CLASSIC pinned, position-based hiss);
reflected kill (disc loot chain). Fold: F1 `/summon fireball` IS live
(handlers.rs:1272) — BARE entity, mask conclusion unaffected; F2 citations;
F3 env-flake note shipped. Gate-2 reproduced twice on committed/folded
bytes (shard-lz_6jirc / shard-pczw7y75); Gate-3 stock 13/13 threads=1
(author) + 11/13+2 transient re-run greens (validator independent); Gate-4
M1-M4 killed + pitch anchor rejected. ORDERING DEVIATION: gate-1 ran AFTER
integration this wave (disclosed; fix-forward). Next: projl/AEC author IN
FLIGHT (op-gate blocker under classification), then remainder cluster →
final re-inventory.

## edge_tax_land_polarbear/panda/parrot trio integrated, 2026-12-19

Based on `536b52d`, committed `d3f3207` (local, NOT pushed). **Gate-1
fresh validator ACCEPT_WITH_RESIDUALS → REJECT(F1) → fix round → RE-AUDIT
ACCEPT (automated non-author review; NOT independent human review)** for the
TRIO family (16 dual! families = 32 rows + 1 self-check): PB attack
cadence-20 + 6.0 damage + telegraph + disjunctive 400..780t anger bracket;
PD gene pairing + health deviation, worried+thunder (isThundering quadratic
ramp), unhappy cascade + CANT_BREED multiset {t0a+3,t0b+3,t0a+18,t0b+18}
(BreedGoal free-partner precondition), baby sneeze first-sequence window
[S,S+20] + ≥21-tick spacing (F1: source guarantees only ≥21 — PandaSneezeGoal
re-rolls with NO cooldown), playful cliff roll; PB4/PD6/PR5 loot (XP leg
excluded — no experience-table datapack in unz/); PR variant clamp + tame/
sit + NoAI-no-gravity. Index chain corrections: HEALTH=9 (memo 13 WRONG),
Panda EAT=20/MAIN=21/HIDDEN=22/FLAGS=23, Parrot VARIANT=20, PolarBear
STANDING=18 — all probe-gated. F3 evidence-integrity lesson: the first
flake bound was VACUOUS (wrong binary, no --ignored) — corrected 40
repeats 39/40; the 1 failure ruled one-off sound-delivery artifact
(mechanism genuinely untraced; no patch per R2/R3 monitor). Gate-2
reproduced on integrated bytes (self-check + 16 uniform
ENT-edge_polarbear_panda_parrot-01 reds + 16 ignored, rc=101,
shard-ml5ghx4u/kj5ktgcb/wipqona6); Gate-3 stock 16/16 threads=1; Gate-4
5/5 + M6 killed. Next: phantom/ghast in gate-3 iteration, then
projectile/AEC → remainder cluster.

## edge_tax_bat_* (bat resting/wake/flight) integrated, 2026-12-19

Based on `39f0577`, committed `c751ec5` (local, NOT pushed). **Gate-1
fresh validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review)** for the BAT family (10 dual! families = 20
rows + 1 self-check; probe files ship as Q1 lineage witnesses — strict
subsets of the law rows, flagged R1): DATA_ID_FLAGS=16 BYTE (AmbientCreature
extends Mob directly; chain Entity 0-7/LivingEntity 8-14/Mob 15/Bat 16),
B-D1 resting semantics (SummonCommand always loads → readAdditionalSaveData
overwrites ctor setResting(true) → absent/0b = AWAKE, only BatFlags:1b
rests — the scout memo's premise falsified by stock probe round 1), B-D4
punch-wake ordering (packet-first → hurtServer wakes before the wake branch
→ ZERO LevelEvent 1025 on punch), B-D5 sound exclusivity (lethal hit =
death sound ONLY, LivingEntity.hurt:1331-1343; pitch [0.76,1.14] via
SoundEntity.id exact attribution), spawn ladder, ceiling/noai scenes, NoAI
health freeze. R1-R4 coordinator fold (comments/docs only; mask ID
unchanged). Gate-2 reproduced on integrated bytes (self-check + 10 uniform
ENT-edge_bat-01 reds + 10 ignored, rc=101, shard-kt97es1o); Gate-3 stock
10/10 threads=1 (shard-rncwgomj); Gate-4 M1-M4 killed + pitch-band anchor
rejection (flaky ~27% kill prob). Exclusions with mechanism: B8 fall
immunity (empty checkFallDamage + NoAI-no-gravity + y-lock), B5 FLAP
(packet Type enum 0-13; registry id 24 unrepresentable), B9 ambient
(unbounded server RNG). Next: trio evidence-fix round in flight (F3 flake
bound rerun), then phantom/ghast → projectile/AEC → remainder cluster.

## edge_tax_cubes_* (slime + magma_cube) integrated, 2026-12-19

Based on `eb14292`, committed `8598403` (local, NOT pushed). **Gate-1
fresh validator ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review)** for the CUBES family (10 dual! families = 20
rows + 1 self-check; entities `1,793 -> 1,814`): C1 size ladder (clamp
[1,127], health (N+1)^2 sanitized 1024, the magma armor 3x-RAW-arg quirk
MagmaCube:65, f32 speed widening), C2 split gate + C3 chain 4->2->1 with
child full health, C4 touch-damage species contrast (0/2.0/3.0, EASY
precondition Player.java:694-696), C7 fall/lava immunity membership
delta, C6 v2 landing-edge squish proof (v1 FALSE GREEN FIXED — v1 sound
assertions were unattributable under global capture), C5-v5 hop counts
with interval bands EXCLUDED (reference cadence 2x(R+1)+10 vs unz R+1 —
the derivation is incomplete, likely airborne-tick gating UNVERIFIED;
inversion table recorded; RETRACTION: the reference server runs REAL
vanilla 26.3 — the earlier defect-class framing was retracted), C8
peaceful + magma despawn t_d+1, C9 XP {3,1,1}, C10 loot size-gates
(getSize() exactly(1) gate). Gate-1 F1-F4/F7 coordinator fold (comments +
self-check band literal 41..=120 -> 41..=117); F5 fast-hit tension
(cited LivingEntity:1293-1307 cooldown vs observed ~1 hit/tick) stays
OPEN-flagged in the ledger — do not author from it. Harness traps
recorded: `Event.id` = protocol packet id (not entity id); sound capture
is GLOBAL (attribution proof required). Gate-2 reproduced on integrated
bytes (self-check + 10 uniform ENT-edge_cubes-01 reds + 10 ignored,
rc=101, shard-iunjjm6l); Gate-3 stock 10/10 threads=1 (shard-tn5mtict);
Gate-4 M1-M5 killed (clamp/meta-18/orb-count/despawn/hop-threshold).
Author hit FOUR step caps with stage-first staging. Next: trio author IN
FLIGHT (polar bear/panda/parrot, copy ent-pbp @ eb14292), then bat ->
phantom/ghast -> projectile/AEC.

## edge_tax_monsters_{pillager,vindicator} + illager loot wave-3 integrated, 2026-12-19

Based on `b74ad96` (local, NOT pushed). **Gate-1 fresh validator
ACCEPT_WITH_RESIDUALS (automated non-author review; NOT independent
human review)** for ILLAGER FAMILY WAVE 3/3 (4 dual scenarios + 3
self-checks = 11 registrations; entities `1,782 -> 1,793`): R7a pillager
crossbow charge chain EXACT offsets (LOADING_START T0+6 / MIDDLE T0+14 /
END T0+25 via the lagged onUseTick counter percent=(k-1)/25; interval
==25; re-charge = shot_tick+1 exactly; idx-17 rise + idx-8 bit0 same
tick; positional Cb::Sound attribution — playSound((Entity) null,...) is
never SoundEntity), R7b target-loss interrupt (fall <= F+4, no END in
[F,F+25], in-scene positive control), R8 Johnny differential (canonical
`Johnny:1b` tag — the setCustomName heuristic does NOT fire on the NBT
summon path; cow DamageEvent cause==Johnny >= 1, bare silence window),
R9a emerald kill-source (killed_by_player pool; /damage-by op satisfies,
/kill does not). **Four mechanism-worded exclusions (anti-deferral
satisfied):** R9b captain bottle — SOURCE-RESOLVED at re-audit: pillager
.json pool omits has_raid -> CAPTAIN_WITHOUT_RAID predicate
(RaiderPredicate.java:14/:16/:23) + hasRaid() consults getRaidAt(pos)
-> a raid-scene captain kill yields ZERO bottles = exactly vanilla
behavior (patrol-captain fixture = future work); R14 door-break —
raiders never converge/collide the door (law traced 240t+no-drop); R15
celebration — raid LOSS unreachable in 620t (corrected flakiness model
p=1/50 per executed tick); R16 shout — RNG-phase-unstable trigger chain
(three runs/three outcomes). Gate-1 F1-F7 folded coordinator-side
(comment/doc-only; F1 = R8 BARE_R8 relocation recorded as UNMASK
PRECONDITION before the family is unmasked on SmolMC). Gate-2 reproduced
on the INTEGRATED bytes: 4 uniform ENT-edge_illager-01 reds + 4 ignored +
3 self-checks green (shard-sxlknqdr/ufiblbxk/qe09tre_/h5539cnk). Gate-3
stock 4/4 rc=0 threads=1 (shard-jgdvprwx/oawtbnaq/qvh8w09c); Gate-4
M1-M6 KILLED (sound offsets x3 / recharge law / idx-17 / Johnny tag;
control mutation-invariant). Defect recorded: vindicator MAX_HEALTH 20.0
vs vanilla 24.0 (never asserted). Author hit FOUR step caps with
stage-first staging; misdirected-resume incident resolved with no byte
impact. Next: cubes author (SCOUT_CUBES_MEMO warm brief), then trio ->
bat -> phantom/ghast.

## edge_tax_monsters_ravager_* wave-2 integrated, 2026-12-19

Based on `fb4ee7e`, committed `835852d` (local, NOT pushed). **Gate-1
re-audit ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review)** for `edge_tax_monsters_ravager_*` ILLAGER
FAMILY WAVE 2/3 (5 dual scenarios + self-check = 11 registrations;
entities `1,772 -> 1,782`): stun→roar chain (50% coin disjunctive
invariant + bounded retry ≤12; ROAR EXACT T+39, roar() T+49, motion
resume T+60; shield full-block 0 residual Q1-proven), roar predicate
matrix (cow 6.0 damage + KB, NoAI pillager no-damage + KB, armor-stand
tag-gated no-damage — `ArmorStand.hurtServer` rejects `mob_attack`),
melee cadence (unhalved ≥20 floor + per-hit immobility; the scout's
"29-cadence" FALSIFIED — RNG-gated via the stun coin — deleted, never
weakened), leaf griefing ON (SectionBlocks reader for frozen-world block
changes; `random_tick_speed 0` leaf-decay confound removed; drops
CONDITIONAL incl. the stick pool — F1 fix: `oak_leaves.json` has three
pools sapling 0.05 / stick 0.02 count 1-2 / apple 0.005), MOB_GRIEFING
OFF negative (in-scenario positive controls; Event 69 predicate-ungated).
**OUTCOME B (defect-candidate filed):** the decompiled
`ROAR_TARGET_WITHOUT_GRIEFING` armor-stand clause is a decompiler
artifact (`Entity.is(Entity)` identity, Entity.java:3265; no
`is(EntityType)` overload) — stock pushes the in-range stand (~4.8m
strongKnockback); the run-dependent zspread assertion was DROPPED (not
weakened) with counter-evidence recorded verbatim. Gate-1 round-1 REJECT
(F1 leaf-drop set missing the live stick pool → latent false-red) →
fix round + re-audit → N1–N6 coordinator doc fold (cardinal labels
restored per Direction.java:34 — the prior F3 was a false positive;
comment/identifier-only proof). Gate-2 5 uniform ENT-edge_illager-01
reds + self-check green rc=101 reproduced on folded bytes; Gate-3 stock
5/5 rc=0 threads=1 on the FINAL integrated bytes (`shard-s2fe_9aa`);
Gate-4 M1–M4 killed (offset / event-id / geometry / gamerule-fixture
surfaces; anchor rejections recorded). Next: illager wave-3
(vindicator/pillager + loot — SCOUT_ILLAGER_WAVE3 memo ready).

## edge_tax_illagers_* wave-1 spellcasters integrated, 2026-12-18

Based on `58d3124`, committed `cc9de9e` (local, NOT pushed). **Gate-1
validated — ACCEPT_WITH_RESIDUALS (automated non-author review; NOT
independent human review)** for `edge_tax_illagers_*` ILLAGER FAMILY WAVE
1/3 (evoker 9 + illusioner 4 + vex 2 dual scenarios + self-check = 31
registrations): parity-gated CAST law (Mob.serverAiStep odd-parity
goal-tick gate + SpellcasterUseSpellGoal warmup/counter — CAST = T_s +
2(w_adj−1), +18 warmup-10 / +38 wololo), fang lifecycle (Event-4 @ w+1,
discard @ w+23 — NOT the scout's w+31; 13-close 5+8 vs 16-LINE pattern),
EV2b spell SERIALIZATION (isCastingSpell self-check supersedes the
"co-firing quirk" — tombstoned), wololo wool idx 18 (AgeableMob chain)
BLUE 11 → RED 14, vex 3-per-cast + limited-life starve cadence (death-
span rem−20 = row + h×20), ≥8-vex summon-gate invariant, IL mirror idx-0
bit-5 flip / blindness HARD-only / bow pitch band, VX charge-flag idx 16
bit 0 (probe-proven anchor; VEX_CHARGE wire-absent) + copy-owner. Slice
SURVIVED AN OUTAGE (author copy deleted by storage cleanup; bytes
reconstructed via session-DB edit-history replay) — gate-1 round-1 REJECT
caught the half-replay signature (EV4 vacuous negative: op cell OP_FANGS
14.0 > FOLLOW_RANGE 12.0 → target drops → window-truncation pass);
round-14 fix + D25 systematic replay audit (behavioral inversion only at
EV4; doc-only inversions EV2/EV7/IL1×3/VX1×2 fixed) + R1-R11 doc fold
(coordinator-side, comment-only proof). Gate-2 `1/15/15 rc=101`
reproduced on integrated bytes (uniform ENT-edge_illager-01 masks);
Gate-3 stock 15/15 rc=0 threads=1 ALL on final bytes (evoker stock14c;
illusioner/vex re-run post-fix); Gate-4 M1-M4 killed (M4 +100 id-anchor
form — the +1 was empirically harmless: consecutive cast-loop ids).
Next: illager wave-2 (ravager cluster) — briefs ready (SCOUT_ILLAGER_MAP
+ SCOUT_ILLAGER_WAVE2/WAVE3 memos).

## edge_tax_monsters_witch_* integrated, 2026-12-17

Based on `65d41cd` (+ 19 concurrent production changes carried untouched),
committed `0e4fcbc` (local, NOT pushed). **Gate-1 validated — ACCEPT_WITH_
RESIDUALS (automated non-author review; NOT independent human review)** for
`edge_tax_monsters_witch_*` (6 dual scenarios W1-W6 + self-check = 13
registrations): wire pairing {9}=26.0 non-default semantics (Witch→Raider
chain, IS_CELEBRATING=16/USING_ITEM=17), heal-drink T0+33 EXACT
(consumeTicks 32 + post-decrement; equipment diff T+1 per
detectEquipmentUpdates-before-aiStep; HEALING id 24 sole eligible branch),
poison splash throw (POISON id 28, effects=custom-effects-count not
asserted), Raider-ignore retaliation (HurtByTargetGoal timestamp guard —
steps(5) honest fix), kill matrix (XP {3,1,1} + no-condition loot + /kill
negative still drops), fire-branch drink under NoAI ({11,24} bounded
invariant; effect application passenger-only-unobservable). Two fix rounds
(F1-F10 + M3/M4; N1-N3/OQ1): falsified round-1 "effects==1" wording
deleted, drink-TYPE assertions added (false "no registry" premise),
equipment-tick tightening, swiftness id 13 (not 16), OP_W4 rename,
EDIT_INVENTORY diff-proof (prior bytes unrecoverable — assert-site
enumeration cross-checked at re-audit round 2, 30 sites). Gate-2
`1/6/6 rc=101` reproduced on integrated bytes (`shard-m5mln5yd`; uniform
D1 masks); Gate-3 stock 6/6 rc=0 153.37s hash-pinned N-round; Gate-4
M1-M4 ALL CAUGHT on N-round bytes + baseline regeneration. Doc-only
fold-ins at integration (R-5 probe round-2 label; rustfmt clean; assert
parity 38/38+28/28). Next: illager wave-1 (spellcasters cluster) from
the local illager scout map.

## edge_tax_monsters_hoglin_* wave-2 integrated, 2026-12-17

Based on `c63bda1` (+ 19 concurrent production changes carried untouched),
committed `cabb59b` (local, NOT pushed). **Gate-1 validated — ACCEPT_WITH_
RESIDUALS (automated non-author review; NOT independent human review)** for
`edge_tax_monsters_hoglin_*` WAVE 2/2 (13 dual scenarios + self-check = 27
registrations): hoglin melee adult dmg 3..8 / baby 0.5 + event-4 + attack
sound + throw (union band [0.18,1.12]×vy[0,0.5] + kb-only exclusion, trap
#29) + interval Δ 41/16 exact; hoglin→zoglin zombification strict >300
(NAUSEA leg excluded, wave-1 oracle gap); repellent pacify with the R12
25t LOS-wall hold against stale sensor memories (trap #28); wire pairing
under NON-DEFAULT-value semantics (R7, wave-1 P8 precedent); H12 corrected
contract — `Monster.shouldDropExperience :121` overrides base !isBaby() →
baby zoglins DO drop (round-7 red was real vanilla); orb-absorption law
(sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1], trap #30); blaze victims (ARMOR 0 → raw
exact damage; zombie ARMOR 2.0 CombatRules scaling documented); op-west +
`by @s` kill form. Gate-2 `1/13/13 rc=101` reproduced on integrated bytes
(`shard-jgjct22t`; 13 uniform D1 masks @ edge_spawn_support.rs:356);
Gate-3 stock 13/13 rc=0 301.03s round-8; Gate-4 M1+M2 assertion-level
kills + byte-invariance verified. Doc-only fold-ins at integration (F1
stale throw-band header/coverage row, F2 stale baby-zero-orbs comment, F3
mutate.sh witness name, R1 trap-#29 flake note; assert parity 126/126,
rustfmt clean). Piglin family COMPLETE (waves 1+2); next: witch, then the
remainder list + final source-backed re-inventory.

## edge_tax_monsters_piglin_* wave-1 integrated, 2026-12-17

Based on `0bd2045` (+ 19 concurrent production changes carried untouched),
committed `7b13ef6` (local, NOT pushed). **Gate-1 validated — ACCEPT
(automated non-author review; NOT independent human review)** for
`edge_tax_monsters_piglin_*` WAVE 1/2 (11 dual scenarios + self-check = 23
registrations): barter (loot-table roll, not ingot — corrected mid-slice;
19-entry/weight-469 table membership+ranges), ADMIRING_DISABLED 400 silent
vanish, zombification strict->300 boundary (tick-diff==1, AddEntity-first,
NAUSEA leg excluded source-backed — never tracker-broadcast to mobs),
peaceful create-gate rewrite (ZOMBIFIED_PIGLIN .notInPeaceful → convertTo
returns null → survives silent), LOS-agnostic retaliation + wire-15 bit 4,
guarded gold-block anger (sealed shell; ANGRY_AT is LOS-ignoring so the seal
cannot mask the hook; survival mining form — creative path recorded gap),
repellent (1,0,1) scan box, wire 16/17/18/19, Fibonacci XP ladders 5→{3,1,1}
/ 20→{17,3}, lethal-branch sound contract. Two fix rounds (F1-F6 + R1-R5):
mod placement after melee (validator caught the parent brief error), P6
anti-vacuity BlockUpdate, mutations on final bytes, self-contained mutate.sh,
citation sweeps (hurtServer vs actuallyHurt), zero-warning claim made true,
tee'd full mutation pipeline, EDIT_INVENTORY diff-proof (prior bytes
unrecoverable — 62/62 assert-site cross-check judged SUFFICIENT at closing
re-audit). Gate-2 `1/11/11 rc=101` reproduced on integrated bytes
(`shard-1mztzkgo`; uniform D1 masks); Gate-3 stock 11/11 rc=0 278.54s
round-7 final bytes; Gate-4 M1+M2 assertion-level kills + revert/hash.
Doc-only fold-ins at integration (nausea_of enumeration, PiglinBrute.java
:34,45-46 anchors, wall-span comment; assert parity 62/62+19/19, rustfmt
clean). Wave 2 (hoglin/zoglin) queued; map the local piglin scout map.

Next: hoglin/zoglin wave 2, then the remainder list + final source-backed
re-inventory.

## edge_tax_monsters_breeze_* integrated, 2026-12-17

Based on `04fd57c`, committed `8fe9f2b` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_monsters_breeze_*` (7 dual scenarios + 1 self-check = 15
registrations) after a fix round + bounded re-audit: shoot cycle INHALE@t_s /
charge AddEntity y=65.185 @ t_s+16 / SHOOT @ t_f / pose 16→0 @ t_s+21 (ttl
semantics re-derived), wind-charge impact 1.0 + op health 19.0 + Cb::Explode
radius 3.0 with no-explosion-entity-damage contrast, long-jump invariants,
fall contract REVERSED source-backed (breeze ∈ `fall_damage_immune.json:20` →
sound gate >3.0 only, NO damage at any height), snowball deflect pair-relation
motion law + DEFLECT SoundEntity, XP 7+3 two orbs + /kill negative. Fix round
resolved D-1 (stale floor(fall−3) prose + B5 fn rename — assertion-neutral),
D-2 (band derivation: NORMAL=2 → uncertainty −3 → σ=0.0517 → |v|⊂(0.62,0.78)),
D-3 (false mobGriefing claim), unused binding. Gate-2 `1/7/7 rc=101`
reproduced on integrated bytes (`shard-g6r5jhi2`; uniform D1 masks); Gate-3
stock 7/7 rc=0 212.92s round-11 final bytes; Gate-4 mutation expectation-
constant KILLED twice (revert hash verified coordinator-side). rustfmt-normalized
at integration (import-order nit; format-only proof: idempotence + assert
parity 48/48 + compile + gate-2). Open: O-1 wind_charge wire-id 48-live vs
49-static harness gap (generated/ids.rs registry request in area doc); Q1
explosion block outcome (Block.java truncated); Q2 ambient unobservable
(playLocalSound empty).

Next: piglin wave (map persisted in the local piglin scout map), then
hoglin/zoglin, the remainder list, and the final source-backed re-inventory.

## ent_stock_witness3 (tier-2 ENT-batch residuals) integrated, 2026-12-16

Based on `32b96b5`, committed `6cdf8fe` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for 13
additive stock witnesses pinning the tier-2 ENT-batch residuals (7 loot rows,
cod named-despawn, orb 6000t discard, zombie cooldown cadence, fire-NBT burn,
dandelion age-lock, penned-zombie 5000t persistence); row-14 (projectile flow
helpers) excluded with verified indirect coverage. Mid-slice gate-1
ACCEPT_WITH_RESIDUALS: F1 (Medium — W10 suppression negatives range-vacuous;
out-of-range attacks silently dropped at `ServerGamePacketListenerImpl.java:2091`
mimic suppression) fixed additively (tracked-position precondition per
suppressed attack; counterexample CLOSED at re-audit — verdict ACCEPT);
round-2 shard failure (random sheep spawn color) fixed source-backed
(`{Color:0}` NBT skips finalizeSpawn; negative index-18 gate — white is the
non-broadcast default); F3/F4 citation fixes folded doc-only; F2 (inherited
W11 tolerance) recorded follow-up. Gate-3 full shard 13/13 rc=0 1099.17s on
final bytes; Gate-4 mutation expectation-constant form KILLED twice (anchor
shifts 1124→1168→1252 tracked honestly; revert hash verified); gate-2
0/0/13 ignored by design (registration verified post-integration via the
runner registry). Harness maintenance alongside: `32b96b5` (rsync/tools-root)
+ `e302c85` (tick-sprint lesson); the author's repeated out-of-scope edits to
integrated main-checkout docs (shulker G4 relabel ×2) reverted + scope
correction issued and acknowledged.

Next: breeze (scout remainder rank 1), then the remainder list + final
source-backed re-inventory.

## edge_tax_monsters_blaze_* integrated, 2026-12-16

Based on `069765c`, committed `ba104db` (local, NOT pushed). **Gate-1 validated —
ACCEPT_WITH_RESIDUALS (automated non-author review; NOT independent human
review)** for `edge_tax_monsters_blaze_*` (8 dual scenarios + 1 self-check =
17 registrations): flags wire index 16 (class-tree re-derivation; SILENT=4),
charge cycle 60/6/6/6 exact intervals (decrement-before-check) with 3
SmallFireballs + 3× levelEvent 1018 + charged 1→0 wire, melee d²<4 with
`/difficulty normal` pin (14.0 = op health 20.0−6.0; EASY-scaled 16.0
rejected), hover asymptote 458/4096 (fixed point re-derived), slow-fall
terminal wire delta −468/4096 (diag −467 within 1/4096 slack), water
sensitivity 1.0/cooldown-hit (empty `bypasses_cooldown` tag), rod p=1/2 +
7+3 XP split + /kill negatives, positional sounds. Gate-2 `1/8/8 rc=101`
reproduced on integrated bytes (`shard-8796bhbo`; uniform D1 masks); Gate-3
stock `8/8 rc=0` 195.82s (lineage 3/8→8/8, traps 7-17); Gate-4 mutation
expectation-constant form KILLED (`Bool(true)` vs `Bool(false)`, core.rs:204)
+ companion PASS + hash invariant (run-1 rsync-bug narrative honest).
Doc-only fold-ins (validator nits #1-#2: S5 asymptote −468/4096, melee +20 /
first fireball hit+80; diff-verified ///+message-only, assert parity 45/45+11/11,
rustfmt clean); nit #3 (pitch band) recorded as follow-up.

Next: ENT-batch witness residuals (tier-2, scoped), then the remainder list
(breeze first) + final source-backed re-inventory.

## edge_tax_monsters_ranged_shulker_guardian_* integrated, 2026-12-16

Based on `d49ab9a`, committed `db14552` (local, NOT pushed). **Gate-1 validated —
ACCEPT_WITH_RESIDUALS (automated non-author review; NOT independent human
review)** for `edge_tax_monsters_ranged_shulker_guardian_*` (9 dual scenarios
+ 1 self-check = 19 registrations): shulker peek/close wire indices (16 DIR /
17 BYTE peek / 18 BYTE color, re-derived from the defineId class tree),
aggro→peek-100→bullet→close lifecycle (LookAtPlayerGoal priority-lock
geometry), closed-vs-open arrow immunity + exact 28.0 damage, ambient
dichotomy (suppressed-when-closed), kill loot (≤1 shell stack, no XP),
guardian land/water ambient variants, elder wet-sponge kill-gated loot,
elder %1200 cadence. G4 (elder cadence) integrates **labeled suite-flaky**:
the contract is jar-verified twice (round-5 DIAG5 + targeted run observed
GameEvent 10/1.0 + Mining Fatigue III amp 2 dur≈6000), an 8-attempt
containment ladder (incl. a fully sealed water box) localized but did NOT
resolve an opaque removal at t=809 while contained (DIAG8: death-drop item
at t=790; drowning timeline/air-pin mismatch; no reachable damage source) —
enderman R3 precedent (proven contract + labeled opacity; test kept
registered, not skipped, not weakened). Gate-2 `1/9/9 rc=101` (self-check
green; uniform D1 summon masks); Gate-3 stock best `8/9` (lineage 0/9→1/8→
8/9); Gate-4 mutation expectation-constant form KILLED at the assertion
level (`left: Some(Byte(4))` vs `right: Some(Byte(100))`, not a timeout)
+ companion green + revert hash verified. rustfmt-normalized at integration
(pinned 1.99.1; format-only proof: idempotence + char-multiset identity +
assert parity 35/4 + compile + gate-2 reproduction `shard-w4j53oxc`).
Gate-1 follow-ups recorded in the area doc (G4 `len()==1` tautology under
await_event's first-match return; duration tolerance broader than source).

Next: blaze (scout remainder rank 1), then the remainder list + final
source-backed re-inventory.

## edge_tax_monsters_ranged_enderman_* integrated, 2026-12-16

Based on `c3f8c40`, committed `e59aa01` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_monsters_ranged_enderman_*` (9 dual scenarios = 18 registrations)
AFTER a full REJECT-fix cycle: R7 towards-teleport bound re-derived (the
8.2 bound permitted positions behind the operator; corrected ≤ 8.95 at the
displacement tick from the displacement formula + fixture geometry;
assertion-inversion sensitivity — immediate fail "got 3.7947", label
disclosed); R4 drop identity name-match → NUMERIC registry id (dirt 55;
grass 54 rejected via self-check control; a real match-pattern bug killed);
R3 exact block-id reclassified as an UNRESOLVED ORACLE GAP (explicitly not
approved coverage); R5 cadence "unreachable" → "no GUARANTEED cadence;
impossibility NOT established"; R6 teleport branch exercised (3 bounded
triggers; disp 9.7558 in bounds) with the unjustified P≤0.001 claim removed
at re-audit. Gate-2 `1/9/9 rc=101` (self-check green); Gate-3 stock `9/9
rc=0` 192.80s; IDX_CREEPY timeout mutant retained/relabeled (assertion-level
sensitivity unproven — honest).

Next: shulker+guardian (scout rank 10), then the remainder list.

## edge_tax_golem_* integrated, 2026-12-16

Based on `12c3839`, committed `aba8a73` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_golem_*` (7 dual scenarios + 1 self-check = 15 registrations): snow
volley/water-drown (throttle model)/trail+griefing/shear, iron heal
lattice (PASS-before-consume) + crackiness exact 0.25 boundary (strict <),
copper wax/scrape/re-wax -1→-2→-1→-2 (events 3003/3004). Drown-row reviewer
contradiction resolved on reproduced evidence (per-call await_event windows;
docblock corrected comment-only; finding WITHDRAWN). Gate-2 `1/7/7 rc=101`
(self-check green); Gate-3 stock `7/7 rc=0` 138.45s; mutation
expectation-constant form killed. Harness patch (copper state read_meta arms)
rides as a recorded PROPOSAL (not applied) for the de-oxidation follow-up.
Also this session: allay support LivingEntity index comment corrected
(`7f84137` — health is 9, not 13).

Next: enderman (scout rank 9), then shulker+guardian (10).

## edge_tax_land_allay_* integrated, 2026-12-16

Based on `55f682f`, committed `e118710` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_land_allay_*` (6 dual scenarios + 1 self-check = 13 registrations):
hand-off tier (give copyWithCount(1) into MAINHAND; take + empty hand;
busy-hand no-op; give sound excludes the actor → observer-only 2.0/1.0) +
dance tier (JUKEBOX_PLAY 20-tick cadence → DATA_DANCING index 16; amethyst
duplicate → twin + EntityEvent 18 + chime + DATA_CAN_DUPLICATE 17 false on
both + 6000t cooldown ordering negative). Delivery loop excluded
source-backed (flight pathfinding + 60t pickup cooldown + RNG throw pitch).
Gate-2 `1/6/6 rc=101` (self-check green); Gate-3 stock `6/6 rc=0` 93.49s;
mutations M1 (re-run pinned to final bytes @interact.rs:90) + M2 (chime
volume; shared support file untouched) killed. Index 16/17 class-tree
derivation independently verified.

Next: golems (scout rank 8), then enderman (9).

## edge_tax_land_armadillo_* integrated, 2026-12-16

Based on `ab36328`, committed `cffd847` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_land_armadillo_*` (7 dual scenarios + 1 unit self-check = 15
registrations): state NBT/wire pairing (ARMADILLO_STATE index 18
independently recomputed), first-tick unroll, exact-tick shed + baby
negative, attack→roll→SCARED@T+12 (tick-order derivation) + HURT_REDUCED +
idle control, brush ×2, baby rejection, empty death loot. Peek/EntityEvent 64
excluded source-backed (≥150-tick refreshed danger unreachable: scared hits
deal 0 dmg, damage cooldown blocks refreshes, /damage refresh kills first).
SmolMC summonability trace-verified absent → uniform D1 masks. Gate-2
`1/7/7 rc=101` (unit self-check passes); Gate-3 stock `7/7 rc=0` 81.42s;
mutation expectation-constant form killed (t0+12→t0+13: FAILED @state.rs:423,
revert hash-verified, companion green). Six validator drift fixes folded
doc/comment-only.

Next: allay (scout rank 7), then golems (8).

## edge_tax_decoration_armorstand_* integrated, 2026-12-16

Based on `74b15d4`, committed `0721dbc` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_decoration_armorstand_*` (5 dual scenarios = 10 registrations):
flag-merge cycle (DATA_CLIENT_FLAGS 15 via class-tree derivation; cumulative
bit rows; unchanged-merge negative), marker no-gravity with falling control,
`/item replace` equip (wire slot ordinal; BODY rejection), survival-break
drops (popResource bands + toss velocity + named stand item), explosion-break
drops (no stand item). SmolMC summonability trace-verified (absent from both
rosters → uniform D1 masks). Gate-2 `0/5/5 rc=101` (uniform masks); Gate-3
stock `5/5 rc=0` 49.03s; mutation M1 expectation-constant form killed
(15→8: behavioral kill @flags.rs:78, byte-exact revert). Validator findings
folded: pose-exclusion rationale corrected (poses ARE runtime-settable via
`/data merge` — follow-up coverage queued), three citation drifts comment-only.

Next: armadillo (scout rank 6), then allay (7).

## edge_npc_villager_trade_* integrated, 2026-12-16

Based on `fd99b87`, committed `9af1b9a` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_npc_villager_trade_*` (3 dual scenarios = 6 registrations): offers matrix
(L1-L5 + farmer L3 + level clamp + Xp restore + L6/nitwit no-trade negatives),
level-up flow (Xp:1 defeats vanilla `ResetProfession`; accumulated thresholds
10/11; orb [8,11]; REGENERATION via index-10 effect particles; event 14),
player-attack event 13. Restock excluded source-backed. **Harness patch rides
with disclosure** (d9ef2b3 precedent): `harness/packets.rs` +13 lines —
VILLAGER_DATA read_meta arm (suite-owner approved; validator re-verified;
level-only exposure disclosed). Gate-2 `0/3/3 rc=101` (uniform mask); Gate-3
stock `3/3 rc=0` 57.22s; mutation re-run pinned to integrated bytes (L5
offers 2→3: target FAILED at the intended assert, revert hash-identical,
companion green). ENT-VTG-02 root-caused to vanilla `ResetProfession`
(`ResetProfession.java:15-30`) and fixed test-side.

Next: armor stand (scout rank 5), then armadillo (6).

## edge_npc_trader_* integrated, 2026-12-15

Based on `d747a8a`, committed `ea0df51` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_npc_trader_*` (17 tests = 8 dual×2 + 1 stock-only; entities namespace
`1,533 -> 1,550`): summon pairing + never-despawn default, DespawnDelay NBT
countdown (exact T+5, frozen while trading, restart round-trip T+60), spawn-egg
interact rejection, far-away no-despawn, merchant offers packet (9 offers +
fresh-field invariants + area-local 0x35 decoder), full trade with XP orb
3+nextInt(4), unpaid-click negative. Feasibility-trace-first; natural spawn /
llama / wander-target / baby / offer-content exclusions source-backed (the
llama-on-interact hypothesis was DISPROVED from `registerGoals`). Gate-2 `0/8/9
rc=101` (uniform ENT-TRD-01 mask); Gate-3 stock `9/9 rc=0` 403.84s; mutations M1
(T+5→T+4) + M2 (9→10 offers) killed with green companions (expectation-constant
form, labeled per the mutation rules). Three LOW findings recorded in the area doc.

Next: villager trade depth (scout rank 4), then armor stand (5).

## edge_tax_boss_dragon_* integrated, 2026-12-15

Based on `92028aa`, committed `1fe17ef` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review; NOT independent human review)** for
`edge_tax_boss_dragon_*` (13 dual scenarios = 26 registrations; entities namespace
`1,507 -> 1,533`). Feasibility-trace-first slice: the overworld-reachable dragon
contracts (`dragonFight == null` path) — pairing, player/explosion-only damage gate
with body scaling `d/4+min(d,1)`, sitting threshold `>50.0` → TAKEOFF, lethal-
while-sitting death sequence (EntityEvent 3 + LevelEvent 1028 + XP 500 player
total), DYING immunity, `/kill` removal, no boss bar, effect immunity, crystal
heal/out-of-range/destruction-explosion. End-only fight logic and RNG-phase branches
excluded source-backed. Gate-2 `0/13/13 rc=101` (uniform D1 summon mask); Gate-3
stock `13/13 rc=0` 203.98s; mutation M1 (expectation-constant control, labeled per
the mutation rules) killed with a green companion.

Next: wandering trader (scout rank 3), then villager trade depth.

## ENT-batch stock witnesses 2 integrated, 2026-12-15

Committed `99c40af` on `b439fe4` (local, NOT pushed). Nine opt-in stock witnesses
(`ent_stock_witness2.rs`, additive registration) pin the remaining high-value
deterministic ENT-batch contracts: bobber 32-block discard, water-bobber bite state
machine (lure/hooked/nibble windows + splash + DATA_BITING idx 9), nibble-retrieve
wear-1 + loot + orb 1..6, cow leather/beef bounds, zombie XP greedy split, baby age
-100 → adult within 102 ticks, fall-kill player-gated loot/XP negatives (zombie/
spider), wheat feeding 10 happy-villager particles. Fresh non-author review ACCEPT
9/9 (automated, NOT human); stock 9/9 rc=0 223.77s; W2 nibble-clear tightened to
source-exact `bite+20..=40` and re-verified on stock; mutation W1 killed (tp inside
the 32-block gate). Four omissions documented with reasons (24000-tick BABY_START_AGE
wall window; throwable per-tick recurrence — `updateInterval(10)`; remaining loot
species rows; creeper-disc/spider-eye probabilistic). ENT files untouched.

Next: ender dragon minimal fight slice (scout rank 2), then wandering trader,
villager trade depth.

## edge_tax_boss_wither_* integrated, 2026-12-15

Based on `44b3109`, committed `1566d74` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review incl. a changed-rows re-audit after an E1-refutation
fix cycle; NOT independent human review)** for `edge_tax_boss_wither_*` (11 dual
scenarios = 22 registrations: boss-bar lifecycle, 220-tick spawn-charge ritual via the
placement path, skull volley, powered-ignores-arrows, nether-star loot, XP split;
entities namespace `1,485 -> 1,507`).

Key corrections from the fix cycle: the 7.0F explosion is the **spawn-charge** event
(`WitherBoss.java:260-265`), not death; the ritual trio is stock-reachable through
`useItemOn → BlockItem.useOn → place → setPlacedBy → checkSpawn` (the author's original
exclusion was refuted and the trio restored, with strict-air flank geometry
`WitherSkullBlock.java:84` and the `onTickingStart` tick-flush model
`ServerLevel.java:2052-2055`); blue-wither arrow immunity is COVERED (aiming primitives
exist). Gate-2 `0/11/11 rc=101` (8× W1 summon masks + 3× W2 placement reds — SmolMC acks
the ritual placements without materializing the skulls or spawning); Gate-3 stock `11/11
rc=0` 278.65s; Gate-4 M1 (bar color) + M2 (ramp denominator) killed with green
companions.

Next: ENT-batch stock witnesses (fishing_deep/lifecycle_deep/loot_xp_matrix/
projectile_matrix — 37 tests, known gap), then dragon/trader/villager-trade author waves
per the local entities remaining scout map.

## edge_tax_livestock_* integrated, 2026-12-15

Based on `0b28c2a`, committed `c3be9fa` (local, NOT pushed). **Gate-1 validated —
ACCEPT (automated non-author review across three bounded group reviews; NOT independent
human review)** for `edge_tax_livestock_*` (11 dual scenarios = 22 registrations:
Mooshroom, Sheep extras, Chicken, Camel, CamelHusk, Sniffer, Goat, Strider, Pig
saddle/boost; entities namespace `1,463 -> 1,485`).

| Filter under `vanilla_likeness::entities::` | SmolMC | Stock 26.3 | Gate-1 & Mutation | Area doc |
|---|---:|---:|---|---|
| `edge_tax_livestock_camel_sniffer::` | `0/4/4` (4 summon masks) | `4/4 PASS` | APPROVE; GA-M1/GA-M2'/GA-M3 killed | [Livestock](areas/entities-edge_tax_livestock.md) |
| `edge_tax_livestock_goat_strider_pig::` | `0/4/4` (3 masks + pig equip red) | `4/4 PASS` | APPROVE; M-A/M-C/M-B' killed | same |
| `edge_tax_livestock_mooshroom_sheep_chicken::` | `0/3/3` (2 masks + sheep breed red) | `3/3 PASS` | APPROVE; C-M1/C-M2 killed | same |

Gate-2 `0/11/11 rc=101` (9 `commands.summon.failed` masks — types absent from
`MobKind` — + ENT-livestock-01 pig saddle-equipment event never sent, ENT-livestock-02
sheep breeding absent; both stock-witness-validated). Gate-3 stock `11/11 rc=0`
451.07s (rerun-2; first attempt SIGTERM'd at 10/11 preserved). Gate-4: 8/8
harness-decoder mutations killed with green companions (scoped EntityEvent reruns
replaced the invalid whole-decoder attempts — the operator gate rides EntityEvent 28);
GA-M4 + SmolMC-side mutants recorded not-performed per §8.4. rustfmt-normalized at
integration with the pinned toolchain rustfmt (idempotent, assert-occurrence parity
31/33/44/1, compile clean, gate-2 reproduced on the integrated bytes `shard-7n_dqdgj`).
Recovery confirmed the original ENT batch (`fishing_deep`, `lifecycle_deep`,
`loot_xp_matrix`, `projectile_matrix`) present + registered — nothing recreated.

Next: remaining uncovered entity families (scout re-inventory: remaining `edge_tax_*`
types incl. bosses wither/dragon, villager/trade depth, metadata/replication deep,
armor stands/allay/armadillo); ENT-batch stock witnesses still a known gap.

## Entity expansion wave integrated, 2026-12-15

Based on `32c9cce`. **Gate-1 validated — `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY; automated non-author review, NOT independent human review)** across all four slices (`edge_bucket2`, `edge_shear2`, `edge_tax_amphibian`, `edge_tax_monsters_melee`). Adds 41 dual scenarios (41 SmolMC + 41 opt-in stock witnesses) and 6 offline boundary/lattice checks (`+88` registrations; entities namespace `1,375 -> 1,463`). Harness `packets.rs` decodes `bucket_entity_data`, `axolotl/variant`, `salmon/size`, `tropical_fish/*`, and `trail` particles.

| Filter under `vanilla_likeness::entities::` | SmolMC | Stock 26.3 | Gate-1 & Mutation | Area doc |
|---|---:|---:|---|---|
| `edge_bucket2::` | `1/6/6` (offline + 6 summon masks) | `6/6 PASS` | `ACCEPT_WITH_RESIDUALS`; mut killed (`PuffState`) | [Fish buckets](areas/entities-edge_bucket2.md) |
| `edge_shear2::` | `0/6/6` (6 summon masks) | `6/6 PASS` | `ACCEPT_WITH_RESIDUALS`; mut killed (bogged rolls `2->1`) | [Snow golem & bogged](areas/entities-edge_shear2.md) |
| `edge_tax_amphibian_` | `2/17/17` (2 offline + 17 summon masks) | `17/17 PASS` | `ACCEPT_WITH_RESIDUALS`; mut killed (`T1` `t0+1->t0+2`) | [Amphibians](areas/entities-edge_tax_amphibian.md) |
| `edge_tax_monsters_melee_` | `3/12/12` (3 offline + 12 MISSING masks) | `12/12 PASS` | `ACCEPT_WITH_RESIDUALS` (re-audit after W-1 fix); mut killed (`C6` crumbles) | [Warden & Creaking](areas/entities-edge_tax_monsters_melee.md) |

Key live-stock fixes applied before integration: `F-3` `TONGUE_WINDOW_PHASE2 = 300` (Phase-1 `RandomStroll` `WALK_TARGET` persistence across `/tp`), `W-6` `EMERGING` exit accepting `STANDING | SNIFFING | ROARING` (`Brain.tick` `startEachNonRunningBehavior` order), `W-4` `time_set(18000)` (preventing daytime zombie sunburn), `W-1` unconditional 40-tick/20-tick decay boundary awaits + `voicePitch`, `C-2` sound vol/pitch checks, and `edge_bucket2` `source: 6` check.

Next: continue expanding uncovered entity families (`edge_leash_*`, `edge_persist2_*`, `edge_tax_aquatic_*`, `edge_tax_livestock_*`, and remaining entity types/tags).

## Entities checkpoint, 2026-12-11 (~03:30)

- **edge_conv (D5 conversion copy-rules) INTEGRATED + COMMITTED (`84a55b7`, local,
  NOT pushed).** gate-2 main-side **0/7 rc=101 1.75s** (`edge_conv_integ.log`,
  lock+memory-gated, trap-released) reproduces author run 5 and BINDS the run logs
  to the polished/integrated bytes; all 7 reds at their intended setup-masked
  preconditions, 7 stock witnesses `ignored`. All four gates empirical: gate-1 fresh
  non-author validator ACCEPT (blocking EMPTY) + re-review PASS after two DOC-ONLY
  polish rounds (chain-exact verified, assert-macros 65=65 byte-identical); gate-3
  stock 7/7 rc=0 117.96s; gate-4 mutation run 2 KILL on the S2 contract-volatile
  line. Area-doc STATUS flipped to **gate-1 validated — ACCEPT** in the bookkeeping
  commit (per the e1b66be→38c5c73 sequencing). Defects ENT-edge_conv-01..07 (all
  MISSING, setup-masked). mod.rs additive (+3, rustfmt-stable). 14 registered.
- **edge_proj (P2, fireball family) DELIVERED** (23 tests = 13 SmolMC [2 GREEN
  parity controls + 11 designed reds] + 10 stock witnesses 10/10 rc=0 85.43s;
  defects ENT-edge_proj-01..10 with -05 RETRACTED; 5 major source-driven mid-session
  corrections incl. the owner-removal-dead-code finding + rocket lifetime [20,31];
  3 mutation controls M1/M2/M3). Coordinator mechanical verification PASS (3 .rs
  cmp-identical + SHA-match; area doc staging-only canonical 50c11c2e…/523; logs
  dev 2/11/10 + stock 10/10 + M1/M2/M3; main untouched). **gate-1 validator
  LAUNCHED** (fresh non-author, automated session) — KEY checks:
  recurrence + inertia constants (`getInertia()` not found by coordinator grep —
  trace it), SmallFireball 5.0/fireball, the owner-removal DEAD-CODE claim, the 11
  reds genuine, the 10 stock witnesses, corrections 2/3/4/5, mutation validity,
  non-overlap vs combat `edge_proj*` + entities projectile modules.
- **Next:** edge_proj gate-1 result → on ACCEPT integrate (copy→main + mod.rs block
  + rustfmt + gate-2 main-side + commit + STATUS flip + bookkeeping). Then launch
  the next P2 family (edge_loot2 I1 / H3 attributes) into the freed slot. Queue
  unchanged: ENT gate-3 stretch tiers, N-4 → combat slice, acquisition-metric
  DISCREPANCY → fidelity slice, edge_evt F-4/F-5/F-6/D-2.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) (~810 lines). 14 unpushed
  local commits (origin/main `e1985e9`; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-11 (~03:15)

- **edge_conv (D5 conversion copy-rules) — gate-1 ACCEPT + INTEGRATION STAGED in
  main working tree, gate-2/commit DEFERRED on `build.lock`** (held by the
  edge_proj author; the coordinator will not fight the lock or poll). All four
  gates carry evidence: gate-1 fresh non-author validator **ACCEPT, blocking
  EMPTY** (9 areas re-derived from `unz/`, incl. the S2 corrected-contract
  determinism, index-16/17 sentinel safety, weakness-particle FF 48 4D 48 bytes,
  and a chased-and-cleared expiry hazard); a targeted **re-review PASS** after the
  F1–F9 polish (support hash independently recomputed, scenarios 65=65 assert
  lines context-identical, S5 window qualifier source-accurate vs LightningBolt's
  two-scan life); gate-2 author-side SmolMC 0/7 rc=101 + stock 7/7 rc=0 117.96s
  (run 5); gate-4 author mutation run 2 **rc=101 KILL** on the S2 contract-volatile
  line (throwaway clone, validator-reviewed; the mutated assert is byte-identical
  post-polish so the kill binds to the integrated bytes — edge_targets precedent
  allows author-run gate-4, no redundant coordinator mutation). Two DOC-ONLY
  polish rounds landed (F1–F9, then the F7 residual: the deltaMovement/onGround
  NOT-covered reason re-based on the AddEntity-`vel` wire surface + the
  expected-value/damping problem, + the F9 `noLootTable()` cosmetic) — both
  coordinator-verified chain-exact (reverse-apply → old-SHA match) and doc-only.
  **Staged in main:** support `da33d579…`/195 + scenarios `227bafa4…`/1250 +
  area-doc `de222aa2…`/539 copied; mod.rs new block appended (93→96, PURELY
  additive, rustfmt-stable); `rustfmt(staged)==main` byte-identity verified ×2;
  area-doc STATUS still "Awaiting validation" (flip deferred to a separate
  bookkeeping commit per the edge_persist `e1b66be`→`38c5c73` sequencing, since
  the flip references the integration-commit hash).
  **Remaining sequence when the lock frees:** (1) gate-2 main-side run
  (`test.sh vanilla_likeness::entities::edge_conv -- --test-threads=4`, expect
  0/7 rc=101 + 7 ignored — binds logs to the polished bytes); (2) integration
  commit (BZ110, local); (3) STATUS flip → "gate-1 validated — ACCEPT (2026-12-11);
  integrated on main (`<hash>`)" (intro L7 + STATUS section) + HANDOFF +
  SESSION_STATE bookkeeping commit; (4) release lock. 7 defects ENT-edge_conv-01..07
  (all MISSING, all setup-masked — `/summon` drops NBT / villager·slime·mooshroom·
  boat not MobKinds / no `/ride` / no lead-use; stock witnesses carry the contract).
- **edge_proj (P2, fireball family) author ACTIVE** (holds the lock; scoping/
  building). Scope: A SmallFireball entity mechanics via FireCharge throw
  (`AbstractHurtingProjectile` recurrence + `SmallFireball.onHitEntity` 5.0
  fireball damage), B residual throwable branches, C 4-type mask catalog
  (SpectralArrow / ghast Fireball / EyeOfEnder / FireworkRocket).
- **Next:** complete edge_conv integration when the lock frees; then launch the
  next P2 family (edge_loot2 I1 / H3 attributes) into the freed slot. Remaining
  queue unchanged: ENT gate-3 stretch tiers, N-4 → combat slice, acquisition-metric
  DISCREPANCY → fidelity slice, edge_evt F-4/F-5/F-6/D-2.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) (804 lines). 14 unpushed
  local commits (origin/main `e1985e9`; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-11 (~00:40)

- **edge_persist FULLY CLOSED.** O-1 citation-drift polish DELIVERED by the author
  (two DOC-ONLY rounds), coordinator-verified, and committed as `5f1dafa` (local,
  13 unpushed): 3 .rs files (16/16 changed lines are `///`/`//!` doc comments;
  assert counts 1/6/56 and line counts 446/145/1105 unchanged vs HEAD;
  `rustfmt(staged)==main` byte-identity verified) + area-doc 3 TARGETED edits
  (Q4 `Entity.java:2384-2386`→`:2381-2383`; coverage-table owner row
  index 18→`:42`/19→`:43`; glowing row `EffectCommands.java:59-60`→`:63-64`).
  STATUS section byte-identical (the `38c5c73` flip preserved); intro line 8
  identical; zero drifted citations remain (grep across all 4 files). All corrected
  citations independently re-verified against `unz/` by the coordinator
  (`Entity.java:2261` UUID save, `:2348-2351` restore, `:2381-2383`
  repositionEntityAfterLoad; `TamableAnimal.java:43` DATA_OWNERUUID_ID — `:42` is
  DATA_FLAGS_ID; `EffectCommands.java:63-64` 5-arg hideParticles form). Author's
  Fix-2 proposal (S9 PATH citation, a `.rs` line) correctly STOPPED-and-REPORTED
  under the no-.rs constraint; coordinator DROPPED it (no drift at S9; optional
  polish only). edge_persist = gate-1 ACCEPT + gate-2 1/1/10 + gate-3 stock 10/10 +
  gate-4 mutation 3/3 + O-1 polish.
- **edge_proj (P2, E-family) LAUNCHED** (fresh vl-author, isolated copy
  `${VL_WORK_DIR:-/tmp/vl-work}/ent-proj`, staging-only): hurting-projectile ENTITY mechanics —
  **A** SmallFireball via FireCharge throw (`ThrowableKind::FireCharge` →
  `ENTITY_SMALL_FIREBALL`=121, `replication/entities.rs:81`; existing test covers
  block-placement only): `AbstractHurtingProjectile` tick recurrence
  (`INITAL_ACCELERATION_POWER`=0.1 :23, `applyInertia` :102-121 air/water,
  owner-removed discard :73-75, `rotateTowardsMovement` 0.2 :85,
  `shouldBurn`→`igniteForSeconds(1.0)` :91-93, `hitTargetOrDeflectSelf` :95-97),
  `SmallFireball.onHitEntity` 5.0F fireball damage (:35-55), `canHitEntity`
  owner-exemption (:138), `onHitBlock` (:57). KEY OPEN QUESTION: SmolMC has no
  fireball-specific tick code beyond the :790 fire-placement — if the spawned
  entity is dead-on-arrival, A becomes a source-backed RED slice. **B** residual
  throwable branches (Snowball has NO `onHit` override — verify; ThrownEnderpearl
  0.0-damage registration :97-99 if uncovered). **C** mask-catalog reds + stock
  witnesses (4): SpectralArrow (crossbow exists, no spectral spawn), ghast
  Fireball (`ENTITY_FIREBALL`=53 in `pvp.rs:387`, no spawn path), EyeOfEnder,
  FireworkRocketEntity. HARD LIMITS: no overlap with combat `edge_proj*`
  (guard/window/trident/loyalty/punch), bow draw, arrow water/lava/pickup,
  bobbers, XP orbs — dedup grep required. Memory-gated + build.lock-disciplined
  (concurrent with edge_conv author).
- **edge_conv (D5) author still scoping** (stock-first, de-duplicated against
  `edge_breed_transform`).
- **Next:** edge_conv delivery → verify + gate-1 + integrate; edge_proj delivery →
  same. Then remaining P2: edge_loot2 (I1), H3 attributes; P3
  (edge_trade/edge_raid/edge_tame/edge_natspawn) held. Queue: ENT gate-3 stretch
  tiers, N-4 → combat slice, acquisition-metric DISCREPANCY → fidelity slice.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) (714 lines) +
  `docs/SESSION_STATE.md` "Numbers log". 13 unpushed local commits (origin/main
  `e1985e9` via a concurrent push; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-10 (~23:55)

- **edge_persist (A4 persistence) INTEGRATED + COMMITTED (`e1b66be`, local, NOT
  pushed).** All four gates carry empirical evidence: gate-1 fresh non-author
  validator ACCEPT (9 areas re-derived from `unz/`; KEY checks — the control
  genuinely exercises restart via REAL APIs `Server::start_with_save` /
  `WorldSave::checkpoint` / `Server::shutdown` so the control/red differential is
  valid, and the S7 snapTo fix moved toward-vanilla with live stock proof);
  gate-2 SmolMC 1/1/10 on main (`edge_persist_integ.log`, compile clean — control
  block-persistence PASS, cow red = clean ENT-edge_persist-01 MISSING defect at
  `edge_persist_support.rs:283`); gate-3 stock 10/10 (`stock3` EXIT=0 86.96s);
  gate-4 mutation 3/3 killed at intended assertions (staged stock.rs cmp-IDENTICAL
  to `.pristine`, no residue). Author delivered un-fmt'd; coordinator rustfmt
  --edition 2024 with `rustfmt(staged)==main` byte-identity verified. Area-doc
  status flipped to gate-1 validated — ACCEPT.
- **O-1 (non-blocking citation-drift ±1-4 lines polish) ROUTED to the edge_persist
  author DOC-ONLY** (validator: "no fixes required before integration"; methods
  correct, no expected-value dependency). O-2 needs no fix (harmless/documented).
  The O-1 fix lands as a polish commit when delivered (area-doc Q4 = targeted edit
  preserving the status flip; .rs citations = copy + rustfmt + verify doc-only).
- **edge_conv (D5 transformation copy-rules) author SCOPING** (stock-first,
  explicitly de-duplicated against edge_breed_transform's conversion-event coverage).
- **Next:** apply the edge_persist O-1 polish when it lands (verify doc-only). Then
  edge_conv delivery → verify + gate-1 + integrate. Then pick the next uncovered
  branch family (remaining P2: edge_proj E1/E2, edge_cart F1/F2, edge_loot2 I1,
  H3 attributes). Queue: ENT gate-3 stretch tiers, N-4 → combat slice,
  acquisition-metric DISCREPANCY → fidelity slice.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) + `docs/SESSION_STATE.md`
  "Numbers log" ~23:45. 11 unpushed local commits (origin/main `e1985e9` via a
  concurrent push; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-10 (~23:25)

- **edge_fish2 (E4 fishing loot) INTEGRATED + COMMITTED (`a709b0a`, local, NOT
  pushed).** All four gates carry empirical evidence: gate-1 fresh non-author
  validator ACCEPT (8 areas re-derived from `unz/`); gate-2 SmolMC 3/7/10 on main
  (`edge_fish2_integ.log`, compile clean — the 7 reds are ENT-edge_fish2-01 clean
  bounded DATA_BITTING defect reports, 6 @ `edge_fish2_support.rs:397` + 1 @
  `edge_drops_support.rs:258`); gate-3 stock 10/10 (`stock4` EXIT=0 451.72s) +
  limit exact-match 3/3 (`stock5`); gate-4 mutation 3/3 killed full specificity
  (mutA never-retrieve / mutB no-despawn / mutC held_rod; restores
  RESTORED-CMP-OK, production pristine). Author delivered un-fmt'd; coordinator
  rustfmt --edition 2024 (1.11.0) with `rustfmt(staged)==main` byte-identity
  verified (formatting-only). gate-1 doc findings F-1/F-2/F-3 + 3 sibling doc
  claims routed to the author DOC-ONLY, delivered + verified doc-only (`diff -u`:
  0 changed lines outside `///`). Area-doc status flipped to gate-1 validated —
  ACCEPT. Bobber limit RESOLVED: 1 hook/angler via `Player.fishing`, second use
  retrieves (`FishingRodItem.use:27-48`); no vanilla global cap (SmolMC
  `MAX_BOBBERS=32` has no counterpart). 4 new test files + mod.rs append-only
  (4 mods, alphabetized per rustfmt).
- **edge_persist (A4 persistence) DELIVERED; coordinator gates 2/3/4 VERIFIED;
  gate-1 IN FLIGHT.** Staging byte-identical to working copy + SHA-256 matches the
  report. gate-3 `stock3` **10/10 EXIT=0** (baby-flag / passenger-relation /
  health / glowing / fire-ticks / sheared / sheep-color / tamed-wolf-owner /
  wither-cadence persistence across same-world restart). gate-2 `smol3` **1/1/10**
  — control `rig_control_placed_block_persists...` PASS (restart mechanism WORKS)
  vs cow red `cow_persists...` FAIL at `edge_persist_support.rs:283` — a VALID
  control/red differential isolating ENT-edge_persist-01 (no mob persistence;
  `world_save/` = item_section + level_rules only). gate-4 mutation **3/3 killed
  at intended assertions** (M1 health @ stock.rs:113, M2 wither-cadence @ :999,
  M3 wolf-owner @ :555); staged stock.rs cmp-IDENTICAL to `.pristine` (no residue).
  Author's fixes evidence-backed (nothing weakened): S7 snapTo cascade (command
  pos wins over passenger NBT Pos, `SummonCommand.java:62-64`), trap-13
  deadlock-mask elimination (unmasked S9's true bug), trap-2 window model
  (unattended restart window cannot tick entities — level 33 outside tick range),
  trap-14 packet-drain. NO harness patch needed (SmolMC restart uses existing
  public APIs). gate-1 delegated to a fresh validator (9 areas; KEY checks: does
  the control genuinely exercise restart, was the S7 fix toward-vanilla not a
  weakening). **Integration HELD** until gate-1 ACCEPT.
- **Next:** on the edge_persist gate-1 verdict — if ACCEPT, integrate (copy → main
  + append the 3 mod lines AFTER edge_fish2's per the author's note + rustfmt +
  gate-2 main-side run + commit); if REJECT, route findings to the author. Then
  launch edge_conv (D5) into the freed slot. Queue: ENT gate-3 stretch tiers,
  N-4 → combat slice, acquisition-metric DISCREPANCY → fidelity slice.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) + `docs/SESSION_STATE.md`
  "Numbers log" ~23:24. 9 unpushed local commits (origin/main `e1985e9` via a
  concurrent push; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-10 (~20:45)

- **edge_targets gate-4 mutation re-run: CONFIRMED — all four gates now carry
  empirical evidence.** The vl-author re-ran the mutant `d2 <= 256.0 → d2 <=
  64.0` (`replication/mobs.rs:898`) against the REWORKED T5 (throwaway freshness
  verified pre-run: player-UP markers ×1/×2, mutation ×1; original mut1.log
  preserved as `edge_targets_mut1_prework.log`). Result `2 passed; 3 failed; 5
  ignored`, EXIT=101. Coordinator verified every verdict against the log:
  **(a)** T2 killed-by (control zombie d²=72.25 > 64 never acquires; baseline-
  pass → mutant-fail = valid kill, §8.4); **(b)** T5 companion PASS **empirical**
  (the deferred analytic confirmation — same-plane d²=4.0 AND one-block-up d²=2.0
  both ≤ 64, pedestal A's vertical silence untouched); **(c)** T4 non-discriminator
  (d²=64.0 exactly, inclusive `<=`); **(d)** main `mobs.rs` CLEAN (line 898 still
  `d2 <= 256.0`, matches HEAD; throwaway mutated-unmerged, `rm -rf`'d after).
  T1/T3 baseline-red excluded. Memory gate 60461/697M, lock held+released.
- **edge_targets PROMOTED to gate-1 validated — ACCEPT (`a16ddb4`, doc-only).**
  Area-doc status flipped: header L8 → "gate-1 validated — ACCEPT (2026-12-10)",
  mutation STALENESS NOTE → "GATE-4 CONFIRMED (post-rework re-run)", STATUS tail
  → "All behavioural tests are gate-1 validated — ACCEPT with all four gates
  carrying empirical evidence". Gate tally: gate-1 re-audit ACCEPT · gate-2
  SmolMC 6/3/8 (`edge_targets_integ_rework.log`) · gate-3 stock 8/8
  (`edge_targets_stock_fix2.log`) · gate-4 mut1 post-rework (`edge_targets_mut1.log`).
  The 3 reds remain the designed defect reports (T1 ENT-edge_targets-01 band,
  T3 ENT-edge_targets-02 pursuit, wolf MobKind mask) — NOT weakened.
- **edge_persist (P1, scout row A4) authoring LAUNCHED** (fresh vl-author,
  background, staging-only). Feasibility verified against source: stock restart IS
  supported (`harness/stock.rs:451`) → stock witnesses are the feasible load-bearing
  evidence; **SmolMC has NO mob persistence** (`world_save/` = item_section +
  level_rules only, no entity section) → a valid MISSING defect report; harness
  restart is stock-only (0 in mod.rs/backend.rs) → SmolMC-side behavioral
  save/reload round-trip needs a saved harness patch (author to design stock-first).
- **Next:** on the edge_persist report — verify staged bytes + counts, integrate
  if clean (register mod.rs additive), else route defects back to the author. Then
  pick the next uncovered branch family (do not stop at batch completion). Queue
  deferred: ENT gate-3 stretch tiers, edge_targets gate-3 stretch tiers, N-4 →
  combat slice, acquisition-metric DISCREPANCY → fidelity slice.
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) + `docs/SESSION_STATE.md`
  "Numbers log" ~20:42. 7 unpushed local commits (origin/main `e1985e9` via a
  concurrent push; coordinator has NOT pushed).

## Entities checkpoint, 2026-12-10 (~20:20)

- **edge_targets gate-1 re-audit: ACCEPT** (fresh non-author validator; gate-1
  only). All F-1..F-13 addressed; the movecheck "vertical-landing defect
  candidate" CONFIRMED not a defect (traced `collision.rs`/`movecheck.rs`:
  faithful vanilla inbound validation). **Validator self-corrected F-4**
  (coordinator verified vs `replication.rs`): SmolMC's mob-tracking gate
  `Replica::tracks_entity` has a real uniform `MOB_TRACKING_CHUNKS=10`→160
  term; the earlier "no 160 cap" framing was wrong (area-doc trap 9 fixed, N-1).
- **The REQUIRED stock re-run caught a gate-3 defect, now fixed + integrated
  (`968c28d`).** T5's stock witness failed (7/8): vanilla ranks mob targets by
  **EYE→FEET** distance (`NearestAttackableTargetGoal.findTarget`→`getEyeY()`;
  `ServerEntityGetter.getNearestEntity`→`distanceToSqr`), so zombie C on the
  pedestal targeted the unreachable operator over p3; SmolMC is **feet→feet**
  (`replication/mobs.rs:890-899`), masking it. Rework = validator's player-UP
  construction (C at base, p3 on the pedestal — nearest under BOTH metrics).
  Main-side verified: compile clean, shard **6/3/8** (designed reds intact, T5
  green), stock **8/8**. N-1..N-6 doc fixes + a stale-doc catch all landed.
- **Gate status:** gate-1 ACCEPT · gate-2 6/3/8 · gate-3 stock 8/8 · **gate-4
  mutation re-run PENDING** (mut1.log predates the T5 rewrite). Area-doc status
  stays "Awaiting validation" until gate-4.
- **Candidate DISCREPANCIES recorded (not fixed — EXPAND mode):** SmolMC
  acquisition feet→feet vs vanilla eye→feet (future fidelity slice); N-4 SmolMC
  EASY zombie damage 1.5 vs vanilla 2.5 (route to COMBAT).
- **Next:** gate-4 mutation re-run, then the P1 expansion slice **edge_persist**
  (A4 entity persistence — SmolMC has none, valid MISSING; verify harness
  save/load tractability before launching).
- Detail: local operational log (`entities/VALIDATION_ENT_BATCH.md`) + `docs/SESSION_STATE.md`
  "In flight" ~20:20. 5 unpushed local commits (origin/main `e1985e9` via a
  concurrent push; coordinator has not pushed).

## Entities integration wave checkpoint, 2026-12-10 (~19:40)

- **edge_targets gate-1 corrections integrated (`61869d2`).** All F-1..F-13
  applied by the fix-cycle author (unz-re-verified) and integrated by the
  coordinator with a rustfmt reconciliation against the concurrent `83576f5`
  CI format pass (the author's copy predated it): copy staged->main + `rustfmt
  --edition 2024` (rustfmt 1.11.0 verified as 83576f5's source); `git diff`
  shows corrections only, zero rewrap-revert. SmolMC shard **6/3/8** == author
  fix4 (`edge_targets_integ_fix.log`); the 3 reds are the designed defects
  (T1 ENT-edge_targets-01 band, T3 ENT-edge_targets-02 pursuit, wolf MobKind
  mask); **T5 now passes**; the movecheck "vertical-landing defect candidate"
  is **RESOLVED — not a SmolMC defect** (terrain-blocked move rubber-band is
  faithful; stock `tp` bypasses collision; T5 LIMITS documents the asymmetry).
  Area-doc status remains "Awaiting validation" (re-audit pending).
- **ENT gate-3 witnesses integrated (`488e7aa`) + fmt fix (`b8c38f4`).** 6
  stock-only `#[ignore]`d witnesses (`ent_stock_witness.rs` ×2 +
  `ent_stock_witness_arrows.rs` ×4) pin committed ENT-batch contracts; SmolMC
  side 0/0/6 by design, stock 6/6 (author `ent_stock_stock6.log`, EXIT=0,
  75.55s). Witness files were not rustfmt-clean as delivered; normalized in
  `b8c38f4` (every hunk verified formatting-only).
- **Concurrent repo events (verified non-destructive).** `83576f5` (rustfmt
  format pass; post-reformat suite health confirmed via the published
  `main-83576f5` run) + `e1985e9` (results publish); **origin/main advanced
  e237634->e1985e9 by a concurrent push** (the 61 prior local commits are now
  published). The coordinator has NOT pushed; HEAD `b8c38f4`, 3 unpushed.
- **In flight (background).** Validator gate-1 re-audit of the corrected bytes
  (fresh non-author session, evidence A-D + E) + edge_targets **stock re-run
  (gate-3, REQUIRED** — F-7 added a stock assertion + F-6/F-7 changed T5 stock
  timing, so the pre-fix 8/8 is stale for T5; running in the preserved copy
  under build.lock).
- **Deferred.** edge_targets mutation re-run (gate-4, recommended — mut1
  predates the T5 rewrite); ENT gate-3 stretch tiers; expansion slices
  (edge_persist P1, etc.) held for a freed heavy slot.
- Ledger: local operational log (`entities/VALIDATION_ENT_BATCH.md`) (integration-wave
  addendum). Full detail in `docs/SESSION_STATE.md` "In flight" ~19:40.

## Full main snapshot, 2026-12-10

The default parity suite at `83576f58b1048277c0d37798251c42b51aa68539`
finished in 1,579.83 s on macOS arm64 with Rust 1.99.1. It recorded
**5,939 passed, 6,741 failed, and 1,969 ignored** across 14,649
registrations. The 12,680 executed tests had a **46.8%** pass rate.
The [history and named outcomes](test-status/README.md#run-history)
record 6,477 failures in red and 264 possible missing features in gray.
Existing ignored cases include opt-in stock witnesses.

All three weather cases omitted from `production-families` passed.
The runner used one general shard with eight test threads and three
single-threaded weather shards. The per-test watchdog was 3,600 s for
this run, and the union accounted for every registration exactly once.
The locked build used the optimizations in `scripts/vanilla_likeness/test.sh`.

Compared by test ID with `production-families`, 1,092 prior failures
passed and five prior passes failed. All five failures came from
`combat::weapons_catalog::<material>_spear::full_charge_melee_damage`
for copper, gold, iron, stone, and wood. The catalog sends the normal
attack packet, which vanilla ignores for piercing weapons
(`unz/net/minecraft/server/network/ServerGamePacketListenerImpl.java`,
`handleAttack` at 2080–2124). Vanilla handles spears through the
`STAB` player action at 1468–1487. Keep these cases in the review queue
for a separate fixture correction.

Local evidence is in `target/vl-status/main-83576f5/`. See
`environment.txt`, `shards.json`, the four raw logs, `combined.log`,
`failures.tsv`, `comparison.json`, and `PROGRESS.md` for the pinned
binary, exact shard filters, runner command, checksums, and validation.
The public result is `test-status/runs/main-83576f5.tsv`.

## Entities wave 3 integration checkpoint, 2026-12-10 (~13:00)

- **edge_ai INTEGRATED (`95f43a5`).** 6/5/10 SmolMC + stock 10/10 green. The
  5 reds are 3 sourced defect groups (ENT-edge_ai-01 invisible-player
  retaliation skip, mobs.rs:799; -02 no TemptGoal; -03 no ambient sounds,
  Mob.java:327). T2 trap-9 stepped-move fix reviewed as legitimate (decoy
  ≤8-block steps; `da < db` invariant preserved). Integration run 6/5/10.
- **edge_ride INTEGRATED (`c72334c`).** 1/18/18 SmolMC + stock 18/18 green;
  all 18 reds summon-masked (ENT-edge_ride-01/02). Two mutation controls
  killed (furnace cap saturates 2.496, `OldMinecartBehavior.moveAlongTrack:166-169`;
  coast 0.96→0.98). Area-doc "0 stock-ignored" Counts-line discrepancy flagged
  for the gate-1 validator. Integration run 1/18/18.
- **edge_breed INTEGRATED (`eb90d32`).** 26 lifecycle scenarios (breeding 6 /
  growth 4 / tame 6 / transform 7 / interact 3) + support + area doc; dual!
  stock witnesses (26 `#[ignore]`d). SmolMC **1 pass / 25 fail / 26 ignored**
  (the pass is the sheep-regrowth scenario; 25 reds = 9 defect groups
  ENT-edge_breed-01..09); stock 26.3 **26/26** green (`edge_breed_stock4.log`,
  lineage 15→20→25→26 — every stock failure fixed from unz/, none weakened).
  Source-derived creeper-witness fixes: blast is `minecraft:player_explosion`
  (`DamageSources.explosion` 256-257 + `DamageTypes.java:55`), not
  `minecraft:explosion`; fire-cooldown DamageEvent swallow (`hurtServer`
  1293-1307) fixed with a y=66 ceiling. Parity-AI windows (`Mob.serverAiStep`
  Mob.java:784-806 alternates `(tickCount+id)%2`; baby at feed+58..61).
  `assert_healthy_no_villager_data` = narrow documented exception (VILLAGER_DATA
  harness-codec gap only). Integration: files byte-identical to the validated
  copy, mod.rs additive, whole-crate compile clean (33s), run 1/25/26 == smol9,
  0-lost verified on the shared-infra subset (edge_drops_support/xpsrc/
  edge_sync_support == recovered-run1.pass). **Gate-1 validated (wave-3
  batch, FINAL ACCEPT 2026-12-10); awaiting gate-3/4.**
- **edge_evt** integrated (`4935258`): EntityEvent catalog — 73 codes 0..=72
  (Q4 answered: constants exist past 32 up to BOAT_LAUNCH=72), generated
  drift-guarded rows + 6 anchors + 15 dual scenarios; SmolMC 9/12/15, stock
  15/15, mutation controls 4/4. Gate-1 source review (fresh non-author
  validator): **ACCEPT conditional on doc correction F-1** (-03 row "five
  families"→six, add code 9 `pvp::finish_using_item`); recommended F-2 (varint
  → raw int entity id comments) + F-3 (ocelot EXPECT aligned to the legitimate
  18 love fall-through) also applied — all text-only; the text-only re-audit
  confirmed all three → **gate-1 ACCEPT (full)** (`e84b9cd`). F-4
  (ocelot window-level positive evidence), F-5, F-6, D-2 deferred non-blocking.
- **edge_targets INTEGRATED (`e453e20`).** Range/distance boundary matrix +
  acquisition bands (the 16-35 probe edge_ai flagged). 8 scenarios (zombie
  band-acquire @24.5 / beyond-range @48 + phase-3 re-approach guard / pursuit-
  target-loss / mustSee LOS gate / attack-box vertical bound; creeper 16;
  skeleton 16; wolf stock-first owner-retaliation LOS gate). SmolMC **6/3/8**
  (integration run `edge_targets_integ.log` == smol5; the 3 reds are designed:
  T1 band ENT-edge_targets-01 — SmolMC under-acquires in (16,35], flat
  `d2<=256.0` at mobs.rs:898 vs FOLLOW_RANGE 35; T3 pursuit -02; wolf fixture
  mask -03); stock 8/8 (author `edge_targets_stock1.log`). Backend finding
  verified at source: `LIBRARY_VIEW_DISTANCE=2` (properties.rs:754) → tracking
  cap `viewDistance*16 = 32` blocks (world/src/lib.rs:222-229); `sim_tick_mobs`
  (mobs.rs:780-824) has no sim-distance filter (far mobs still tick). Author
  trap-9's `min(160,32)` has a spurious 160 term — noted for gate-1. 0-lost
  98/99 (1 stale rename from prior `9eccc06`). **Awaiting gate-1** (fresh
  validator to queue).
- **Staged launch artifacts (ready, memory-gated):**
  local operational log (`entities/NEXT_validator_batch_message.md`) (gate-1 review of
  edge_sync2/ai/ride; edge_breed to queue), `NEXT_edge_targets_PROMPT.md`
  (range-boundary matrix + 16-35 acquisition-band probe, staging-not-main),
  `NEXT_ent_gate3_stock_PROMPT.md` (ENT gate-3 stock-witness pass, E3-ranked).
- **Commits since the ~13:00 checkpoint:** `4935258` (edge_evt) + `8e62370`/
  `e84b9cd` (edge_evt gate-1 corrections + ACCEPT full), `e453e20`
  (edge_targets), plus state/Numbers. All local; origin/main still `e237634`
  (**59 unpushed — no push without authorization**).
- **Next:** edge_targets gate-1 source review (fresh non-author validator;
  includes the trap-9 `min(160,…)` correction) + ENT gate-3 stock-witness pass
  under the memory gate; then gate-4 mutations (E4 M1-M7), edge_persist, and
  scout P2 (`edge_proj`, `edge_fish2`, `edge_loot2`, `edge_conv`) / P3
  (`edge_trade`, `edge_raid`, `edge_tame`, `edge_natspawn`). Do not stop.

## Entities wave 3 checkpoint, 2026-12-10 (~10:20)

- **ENT batch gate-2 DONE.** The corrections verification job (09:39,
  local operational log (`entities/ent_verify_*.log`)) confirmed the validator's
  predictions exactly: the corrected fishing T1 fails with the designed
  discrepancy signature ("RemoveEntities arrived at Some(1201)"), the
  corrected projectile melee test is now correctly red (CMB-27 report, no
  longer a false pass), and the established
  `combat::edge_melee_validation::attacking_stuck_arrow_disconnects`
  (=`arrow_target` contract) is independently red on the same defect.
  Validator session pinged for the gate-2 record + gate-3/4 scoping.
- **edge_drops fully stock-verified: 82/82 witnesses green.** Closeout
  history: rerun1 77/82 (advancement-toast noise) → `is_noise` fix → rerun2
  81/82 → the one failure root-caused in `unz/`: granting a netherite tool
  fires `obtain_netherite_hoe` (`rewards.experience: 100`,
  `InventoryChangeTrigger` via `ServerPlayer.java:383`) and the witness
  measured the ABSOLUTE SetExperience total (100 + 1 orb = 101). Fix
  (`41ea2b2`): `mining()` measures the XP GAIN DELTA over a setup baseline
  (the file's `furnace_row` pattern). Verified: stock module 9/9 rc=0;
  SmolMC pass list identical to run1 (0 lost).
- **edge_sync2 INTEGRATED (`40a1fec`).** 161-row generated EntityTypes
  cadence/tracking matrix (derive script + anchor test over 14 rows, all 8
  MobCategories), 60-tick position-refresh witness: stock 1/1 green (author
  run), SmolMC side a documented NoAI setup mask; author's mutant control
  killed. Integration run reproduces 1/1/1 exactly (`edge_sync2_integ.log`).
  H2 metadata-accessor / H3 attribute matrices flagged for follow-up.
- **Wave 3 children (4 at cap):** edge_sync2 DONE; `edge_evt` (EntityEvent
  code catalog, scout A7/recommendation #2, session
  automated session) LAUNCHED ~10:09; edge_ai (code final,
  build job retrying for the lock), edge_breed (6 files + doc, iterating),
  edge_ride (resumed after a mid-work session death; 3 files, stock
  iteration) still running.
- **Commits this checkpoint:** `82203b9` (SOURCE_COVERAGE), `b424785`
  (state), `8717a26` (spawn-06 MAX_MOBS resolution), `9eccc06` (ENT
  corrections), `885b000` (re-audit ledger), `c88f8f2`/`0976aaa`/`e0bb53f`
  (state/Numbers), `41ea2b2` (xpsrc delta fix), `40a1fec` (edge_sync2).
  All local; origin/main still `e237634` (unpushed).
- **Next:** integrate edge_ai/edge_breed/edge_ride as they return (review →
  register → run → 0-lost compare → commit → fresh validator each); ENT-batch
  stock-witness authoring (gate-3) + mutation runs (gate-4) when a slot
  frees; edge_sync2 H2/H3; then scout P2 (`edge_proj`, `edge_fish2`,
  `edge_loot2`, `edge_conv`) and P3 (`edge_trade`, `edge_raid`, `edge_tame`,
  `edge_natspawn`). Do not stop at batch completion.

## Entities E2E recovery and wave 2, 2026-12-10

Objective: exhaustively expand the Entities test suite end to end
(test-only, EXPAND mode; failures are defect reports; production untouched).
This is the Entities slice of OUTSTANDING T7.

- **Recovery.** Both unfinished authoring waves were recovered into the
  worktree and committed as `a13d6fa` (35 files, +14,306 lines):
  - ENT batch: `fishing_deep.rs`, `lifecycle_deep.rs`, `loot_xp_matrix.rs`,
    `projectile_matrix.rs` — byte-identical to the ENT-FISH/-LIFE/-LOOT/-PROJ
    isolated copies (verified by diff before the copies were deleted, freeing
    112 GB). The ENT-LIFE agent report is preserved at
    local operational log (`entities/ENT-LIFE-final-report.md`). This batch has no stock
    witnesses yet and no area docs except `entities-loot_xp_matrix.md`.
  - Wave-1 edge batches: 23 `edge_drops/edge_spawn/edge_phys/edge_sync` files
    plus their four area docs, recovered from `${VL_WORK_DIR:-/tmp/vl-work}/ent-edge_*`. The
    drops and spawn docs had unfilled placeholders; they are now filled from
    the authoring logs and marked as coordinator-reconstructed.
- **Setup fix with the recovery.** The edge_drops inventory helper expected
  `/item replace ... with <known item>` to reply
  `commands.item.entity.set.success.single`; vanilla replies
  `commands.item.entity.replace.success.single.known_item`
  (`unz/net/minecraft/server/commands/item/EntityItemAccessor.java:73,85-86`;
  the edge_spawn and edge_sync agents had recorded the same key). The helper
  now expects the vanilla key, unblocking edge_drops' 10 stock witnesses for
  a rerun that is still pending. The same wrong key had caused edge_spawn's
  first-run `name_tag_makes_a_mob_persistent` stock failure (fixed by its
  author, confirmed green on rerun).
- **Baseline run.** Integrated entities shard on the recovered tree
  (local operational log (`recovered-entities-run1.log`), `target/vl-check`,
  `--test-threads=4`): **719 registered, 99 passed, 410 failed, 210 ignored**.
  Against the 2026-12-10 03:13 wave-1 full run (292 tests, 75 passed): 0 lost
  passes and 0 new failures outside the new modules — the 203 new failures are
  all `edge_*` first-failure defect reports. Per slice (pass/fail/ignored):
  edge_drops 5/101/82, edge_spawn 8/36/43, edge_phys 10/43/52, edge_sync
  1/23/23. Dominant SmolMC defect families blocking the new scenarios:
  `/summon` of non-MobKind types and of `minecraft:item` with NBT, mob
  selectors (`argument.entity.notfound.entity`), summon NBT ignored, no XP
  orbs, no fall damage, no breeding, spawners inert.
- **Wave 2 (running as child sessions at 04:45).** vl-scout: full entity
  source inventory vs coverage → local operational log (`entities/SCOUT_INVENTORY.md`)
  (drives waves 3+). vl-author `edge_ai` (mob AI/goals/targeting) and
  vl-author `edge_breed` (breeding/taming/growth/transformations), each in
  `${VL_WORK_DIR:-/tmp/vl-work}/ent-edge_<slice>` with mandatory stock witnesses.
  vl-validator: source-only adversarial audit of the ENT batch →
  local operational log (`entities/VALIDATION_ENT_BATCH.md`). Queued next: `edge_ride`
  (vehicles/mounts/leash), validators for the wave-2 batches, the edge_drops
  stock rerun, then the scout's ranked families (villagers/trading, raids,
  bosses, metadata/attributes, cross-mechanic negatives).
- **Memory constraint (operational).** The session's resident 32 GiB Splash
  model holds ~35 GB wired, so machine baseline usage is ~48-56 GB and
  `buildgate.sh` (admits below 48,128 MB) can never admit a job. Manual
  protocol in force: one heavy cargo job at a time via
  local operational log (`entities/build.lock`), `memused.sh` check before each build
  (wait if > 50,000 MB), `CARGO_BUILD_JOBS=2 nice -n 10`, `--test-threads=4`
  (SmolMC) / 2 (stock). Total memory must stay at or below the user's 56 GB.
- **Not done / pending.** edge_drops stock rerun (10 witnesses); independent
  validation of every recovered batch (all remain **Awaiting validation**);
  stock witnesses for the ENT batch; wave-2 results; the perf/integration
  lane (local operational log (`integ/series/`) empty) is paused, not abandoned.

## Production command families and server.properties, 2026-12-08

- Five production command families were built in isolated copies and
  merged one at a time: scoreboard, teams, tags and trigger (`790fc34`);
  setblock, fill, clone, execute, data, function and datapack (`d557265`);
  chat, messaging and admin (`e47a87e`); experience, game modes including
  spectator, spawn points and kill (`08f2e8f`); weather, world border, tick,
  seed and forceload (`e862496`). Merge notes are in
  [SESSION_STATE.md](../SESSION_STATE.md).
- `a69b0f4` leaves one periodic time packet: vanilla's empty-clock-map
  `SetTime` every 20 ticks (`MinecraftServer.forceGameTimeSynchronization`).
  The env merge had added it on top of an existing every-20-ticks clock
  broadcast, so each world sent two per second.
- `4439b60` reads and writes a vanilla `server.properties` and sets the
  default `max-players` to 20. The value appears in Login, the status ping
  and `/list`. A full server refuses logins with `server_full` unless the
  op entry has `bypassesPlayerLimit`. It also adds spawn protection, the
  whitelist keys, the idle timeout, the compression threshold, `motd`,
  `enable-status`, `max-world-size`, and difficulty and game mode at
  start. [SERVER_PROPERTIES.md](../SERVER_PROPERTIES.md) lists every key
  and says which ones SmolMC honours. The harness Login uses the same
  `max-players`.

The [full snapshot](test-status/README.md) (`production-families`, revision
`4439b60`) took 899.31 s with `--test-threads=8`. It passed 4,786 of 12,325
executed tests (38.8%), with 7,539 failures and 1,688 ignored. Three
180,000-tick weather tests were skipped (`--skip natural_rain_starts_by_game_time_180000
--skip natural_rain_lasts_12001_to_24001_ticks --skip
edge_waudit_env_weather_clear_default_duration`) because they exceed the
600 s watchdog. Their stock witnesses also drop out of the registration
list, which leaves 14,013 registrations.

Compared with `game-rules-mining`, 268 tests became passing, and the
test-by-test check found no test that passed before and fails now. By
category, World went from 346 to 589, Combat from 865 to 885, Protocol
from 22 to 26 and Survival from 104 to 105. Blocks, Crafting, Entities and
Items did not change. The World shard went 411 → 589 across the merges and
the Combat shard 646 → 885. The run log, registration list, failure index
and pass lists are under `target/vl-status/production-families/`. The run
reused the `target/vl-check` build.

## Game rules and mining timing, 2026-12-08

- `d99f024` adds a per-world catalog of 58 game rules, the
  `/gamerule`, `/difficulty`, and `/defaultgamemode` handlers, and the
  operator-only difficulty and game rule packets. Hot-path rule reads use
  atomic slots. Checkpoints keep changed rules and the difficulty lock in
  `level.smol` (`SMOLGR01`), alongside the V1–V7 world saves.
- `fbb5158` schedules mining feedback on the instance's tick boundaries
  and sends delayed block destruction on the following client-visible tick.
  The source reference is `ServerPlayerGameMode` and the order of chunk
  broadcasts and entity ticks in `ServerLevel.tick`.

The [full snapshot](test-status/README.md) took 707.66 s and passed 4,518
of 12,328 executed tests (36.6%), with 7,810 failures and 1,691 ignored.
Compared with the previous snapshot, 193 tests became passing and every
previous pass stayed green. The game rule catalog passed 115 of 116
cases. The remaining case expects feedback from disabling
`send_command_feedback`. All six previous early-stop mining regressions
passed both the focused rerun and the full run. The focused rerun also
passed the level-rules sidecar round-trip and corruption check.

The build log, tested revision, and diagnostics are under
`target/vl-status/game-rules-mining/`. The build reused the existing
optimized parity target with incremental caching disabled.

## Command core and full registries, 2026-12-08

- `719b1ed` adds persistent operator permissions, a local console command
  source, permission-filtered vanilla command trees, and harness operator
  and console hooks. Handler coverage is listed in the
  [command core guide](../COMMAND_CORE.md).
- `a3f6b09` adds 1,658 item IDs and 35,723 states across 1,286 blocks.
  Numeric lookups use indexed tables. The generators and reference checks
  remain in `scripts/` and `reference-tests/`.
- The parity snapshot for these commits uses the pre-existing
  `target/vanilla-likeness-opt` directory with `CARGO_INCREMENTAL=0`. The
  compilation, registration list, tested revision, and run log are under
  `target/vl-status/command-core-registries/`.

The [full snapshot](test-status/README.md) took 700.43 s. It passed 4,325
of 12,328 executed tests (35.1%) and recorded 7,703 red, 300 gray, and
1,691 ignored. Compared with the previous snapshot, 1,477 tests became
passing and six mining-matrix tests went from passing to failing. The
focused rerun reproduced all six early-stop failures with hoes. The
failure index has zero operator or console prerequisite failures. The
named differences and focused rerun are in `outcome-changes.tsv` and
`mining-rerun.log` alongside the run log.

## World production implementation, 2026-12-08

The user authorized production changes to World, with throughput and resource
use ahead of parity. The changes landed in `ebe6937` over `7ecf851`.

- **Chunk interest and flow control.** `ChunkView` keeps sent and missing
  masks, so settled views avoid scanning. It sends by squared chunk distance
  and sends the center before x-major forgets. The sender starts with 9
  chunks and 1 outstanding batch, then opens a 10-batch window and floors a
  client quota clamped to 0.01–64. An incomplete view wakes when it can send.
  World switches drain outstanding acknowledgements. References in `unz/`
  are `PlayerChunkSender`, `ChunkMap.updateChunkTracking` and
  `ChunkTrackingView.difference`.
- **Skylight and terrain delivery.** Skylight reads palette sections once
  per chunk and applies sparse overrides into a contiguous work region.
  Fully illuminated layers above the work frontier are skipped. Chunk
  streaming searches the immutable light index by chunk coordinate and
  encodes a light packet with one output allocation. Placement collision
  visits gameplay members of the edited world. The existing shared worker
  and transaction limits still govern edits.
- **Play connection behavior.** Keep-alive challenges and expiration share a
  15-second cadence measured from send time. Movement and chat validation
  send the protocol 777 translated disconnect reason. After PlayerLoaded,
  inbound movement can trigger an absolute teleport resend at the first
  eligible 21-tick boundary. Rotation stays responsive during the wait.
  Resends use a new ID and share the original 10-second acknowledgement
  deadline. An acknowledgement for a different ID leaves the active
  teleport pending. Matching acknowledgements still have to confirm the
  server's destination. References in `unz/` are
  `ServerCommonPacketListenerImpl` and `ServerGamePacketListenerImpl`.

Median measurements on local arm64 macOS, five alternating before/after
runs. The view measurements use `rustc 1.100.0 -O`. The lighting
measurements use `rustc 1.99.1` with opt-level 2 and dev assertions.

| Isolated measurement | Baseline | Updated |
| --- | ---: | ---: |
| Chunk view size | 308 B | 220 B |
| Settled view query with mixed hit/miss coordinates | 27.09 ns | 1.33 ns |
| Shift one chunk and reconcile | 426.66 ns | 53.29 ns |
| Fill a fresh 25-chunk view | 1,378.90 ns | 83.66 ns |
| Recompute lighting after a two-block terrain transaction | 18.408 ms | 3.026 ms |

The skylight harness compared every output section and byte across 24
old/new fixtures with clipped borders, mixed palettes, edits and high
blocks. These are isolated CPU and memory measurements.

The verified World suite ran all 1,650 registrations in 110.42 s. It
reported 160 passes, 896 failures, and 594 opt-in stock witnesses ignored.
Baseline was 117 passes, 939 failures, and 594 ignored. The named comparison
found 43 new passes and zero regressions. The regular workspace suite
reported 209 passes and 9 ignored with zero failures. Workspace Clippy
with warnings denied and formatting checks passed. Benchmarks, the named
outcome changes, and test logs are under `target/vl-status/world-production/`.

The [README snapshot](test-status/README.md) reran all 14,019 parity
registrations at `ebe6937`. It recorded 2,854 passes, 9,474 failures, and
1,691 ignored. The full run reproduced all 43 new World passes and found
two prior passing Survival cases now failing.
`first_drowning_damage_after_320_ticks` and `drowning_repeats_every_20_ticks`
also failed when rerun with one test thread. Both reported drowning damage
one tick earlier than expected. The full run and serial rerun are under
`target/vl-status/world-optimization/`.

Replay the integration test and the chunk-view microbenchmark from the
repository root.

```sh
scripts/vanilla_likeness/test.sh vanilla_likeness::world:: --offline --locked -- --test-threads=8
scripts/cargo-local.sh test --workspace --offline --locked \
  --target-dir target/vanilla-likeness-opt \
  --config 'profile.dev.package.smolmc-world.opt-level=2' \
  --config 'profile.dev.package.smolmc-chunks.opt-level=2' -- --test-threads=6
python3 target/vl-status/world-production/bench.py
```

The same directory has `light-bench.rs` and the baseline lighting module.
Compile the harness with the repository Rust compiler, `-C opt-level=2
-C debug-assertions=on -C overflow-checks=on`, the warm test directory
as `-L dependency=target/vanilla-likeness-opt/debug/deps`, and the
current world crate's rlib from that directory as `--extern smolmc_world=…`.

The runtime still uses the existing fixed 25-chunk view budget. Vanilla
distance 2 plus the neighbor buffer has 49 chunks, so footprint and
entered-column counts differ. The Play sender is per connection, with no
new per-world thread, timer, or dependency. Protocol IDs and V1–V7 save
formats are compatible. Roll back by reverting this production diff
together with its protocol probe changes. Operator grants, broader view
distance negotiation, environmental simulation, and periodic latency
broadcasts remain open. The largest remaining test groups are game rules
(116), the command matrix (42), score arithmetic (28), and experience
boundaries (27) in that snapshot.

## World edge-case coverage COMPLETE, 2026-12-08

The World category got the combat treatment: 7 slices, a completeness audit
and a residual pass, under [WORLD_EDGE_BRIEF.md](WORLD_EDGE_BRIEF.md). The
completion record is [areas/world-edge_waudit.md](areas/world-edge_waudit.md).
No row is coverable-but-unauthored or waiting on a harness capability. The
summary, harness additions, defects and suspected-wrong existing tests are in
[areas/world.md](areas/world.md#edge-case-expansion-2026-12-08-world-complete).

- Integrated World run (`target/vl-status/world-final.log`, 8 threads):
  1,650 registrations, 117 pass, 939 fail, 594 ignored. The new cases are
  633 SmolMC tests (47 pass) and 591 stock witnesses, all passing on vanilla
  26.3. Some passed only on a rerun alone after multi-agent load; the slice
  docs record which.
- Harness: `harness-world-2026-12-08.patch` (StockOptions: ops levels,
  properties, distances and the RPC management server, same-world restart,
  join without PlayerLoaded) and `areas/world-edge_wres-harness.patch`
  (resource-pack replies, wide inbound frames). Both are applied.
- Next categories by the same method: Protocol, Items, Survival, Blocks,
  Entities, Crafting. See OUTSTANDING.md.

## Combat edge-case coverage COMPLETE, 2026-12-08

Goal (user): completely cover combat vanilla-likeness edge cases from `unz/`.
Done in three waves (14 slices, brief: [COMBAT_EDGE_BRIEF.md](COMBAT_EDGE_BRIEF.md)).
The completion record is the audit matrix in
[areas/combat-edge_audit.md](areas/combat-edge_audit.md): every combat-relevant
item is covered by a named test, or is not coverable (RNG without a useful
bound, or no wire effect) with the reason given. The summary, harness changes
and new defect groups are in [areas/combat.md](areas/combat.md#edge-case-expansion-waves-2-and-3-2026-12-08-gap-closure).

- Integrated combat run (`target/vl-status/combat-final.log`, 8 threads):
  3,625 registrations, 635 pass, 2,033 fail, 957 ignored. Waves 2–3 added
  482 SmolMC cases (20 pass) and 466 stock witnesses (all pass on vanilla
  26.3, some only on a rerun alone after multi-agent load, as each slice doc
  records).
- Harness: component decoders, `harness-2026-12-08.patch` (dimension-aware
  chunks, vibration particle, stock port leases and identity check, applied),
  hardcore stock profile.
- Durable copies of all slice working files: `target/vl-recovered/combat-wave2/`.
- Next work is SmolMC parity, not more combat tests. The largest unlock is
  PRM-01 (operator grant and console), then item components, the missing
  items, blocks and mobs.

## Combat edge-case expansion checkpoint, 2026-12-07 (latest)

Seven parallel slices, each authored in an isolated copy under
`${VL_WORK_DIR:-/tmp/vl-work}/combat-<slice>` from `unz/` only, added 798 SmolMC cases and
341 stock vanilla 26.3 witnesses to `combat::edge_*`. No production code,
shared harness file or existing test was edited. Main's `combat/mod.rs`
registers the new modules at the end of the file.

- Integrated run (`target/vl-status/combat-expanded.log`, 8 threads):
  2,677 combat registrations, 614 pass, 1,572 fail, 491 ignored. The new
  cases: 118 pass, 680 fail. Every stock witness passed in its slice's
  final stock run (see each slice doc for reruns after `INFRA:` guard trips).
- The 46 failures in the default-thread baseline that had passed before
  were load-induced ENV failures; all pass at 4 and 8 threads.
- Slice docs: `areas/combat-edge_{melee,enchant,defense,death,mobs,proj,effects}.md`.
  Summary, root causes, suspected-wrong existing tests and harness requests:
  [areas/combat.md](areas/combat.md#edge-case-expansion-2026-12-07-seven-slices).
- Not refreshed: the README status grid and `test-status/` history. Those need
  a full named suite run (`test-status/README.md`, "Record another run").
- Biggest blockers for SmolMC parity on the new cases: PRM-01 (operator
  grant/console, ~300 cases), item components (enchantments, 180 cases),
  CMB-01 items, unsupported effects.

## README status snapshot, 2026-12-07 America/Toronto

The full named run selected 10,534 registrations and finished in 403.79 s.
It recorded 2,612 passes, 7,711 failures, and 211 ignored cases. The README
grid shows each category in green, red, and gray order. It splits the
failures into 2,440 red and 5,271 gray squares using the
diagnostics from `index_failures.py`. The run log, registration list, and
failure index are under `target/vl-recovered/logs/visual-status/`. The
[status history](test-status/README.md) records the snapshot, links the
per-test outcomes, and gives the refresh commands.

## PvP completion checkpoint, 2026-12-07 (native PvP, second pass)

### Latest verified state

- Every item on the "Remaining PvP work" list in
  [areas/combat.md](areas/combat.md) now has tests. Eight new area modules:
  `pvp_support` (exact-tick driver and helpers), `pvp_quick_charge`,
  `pvp_ammo`, `pvp_trident`, `pvp_kinetic_motion`, `pvp_mace_tiers`,
  `pvp_death_routing` and `pvp_scoreboard`. Together they add 77 SmolMC
  scenarios, 77 stock witnesses running the same code, and 4 arithmetic
  port tests. Status: **Awaiting independent validation**.
- Stock vanilla 26.3: all 77 witnesses pass in their final logs.
  Quick Charge 8/8, ammo 13/13, trident 13/13 and kinetic 11/11 ran
  after the driver guard was added; mace 18/18, death routing 8/8 and
  scoreboard 6/6 ran in the consolidated pass. Before the guard, one
  consolidated run gave a false contact at ticksUsed 316: a catch-up
  tick closed the exact-tick window. The driver now fails with `INFRA:`
  on such windows.
- SmolMC: the 4 port tests pass and all 77 scenarios fail at their first
  check. 51 stop at unrepresentable items (CMB-01), 19 at the operator
  fixture (PRM-01) and 1 at the spectator fixture (CMB-26). Six reach
  vanilla assertions: CMB-29 (creative target takes arrow damage), CMB-30
  (creative shooter's bow wears), CMB-31 (arrow DamageEvent names the
  shooter as direct entity), CMB-32 (two cases: no advancement
  announcement). One case is open: `fixture_vitals(5.0)` is not visible to
  the client. Per-case first failures are in `smolmc-outcomes.tsv`.
- Oracle mutations, two, reverted and checked with `diff -q`: windup
  `>= 0` → `>= 1` and the mace mid-tier slope 2.0 → 2.1 each failed their
  stock witness.
- The traps found in vanilla source are listed in areas/combat.md:
  head-yaw lag for spears, the resting motion of server players, a
  knockback-only stab sending no motion, spears breaking boats, Wind
  Burst's inclusive 1.5 versus the smash's exclusive 1.5, held-item death
  messages, and blocked arrows still awarding Take Aim. Two existing
  expectation sets may conflict with these and are listed as open
  questions there: the SmolMC-only windup cases in `pvp_kinetic`, and
  zero resting motion in `knockback.rs`. Neither was changed.
- Not covered: cross-dimension persistence. The harness cannot decode
  Nether chunk packets (play 0x2e), which needs a shared-harness fix.

### Exact player-tick driver

`tick freeze` leaves players ticking, so the driver in `pvp_support` sets
`tick rate 4` and uses each `time query gametime` reply as one tick
boundary. Packets sent right after a reply are handled before the next
player tick. A gap under half a period between replies, or a send later
than 80% of a period, fails with `INFRA:`. `begin_exact`, `send_exact`, `ticks_exact`, `settle_exact`
and `end_exact` fall back to the virtual clock on SmolMC.

### How this was run

Isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/pvp` (`scripts/vanilla_likeness/isolated_copy.sh pvp`),
with the main checkout's `.tools`, `CARGO_TARGET_DIR=${VL_WORK_DIR:-/tmp/vl-work}/pvp/target`,
`VL_REFERENCE_ROOT=$REPO_ROOT` and
`VL_JAVA=/opt/homebrew/opt/openjdk@25/bin/java`:

    scripts/vanilla_likeness/test.sh 'vanilla_likeness::combat::pvp_mace_tiers::' --offline -- --test-threads=8
    scripts/vanilla_likeness/test.sh 'vanilla_likeness::combat::pvp_mace_tiers::stock_' --offline -- --ignored --test-threads=4

Logs are in `target/vl-recovered/logs/pvp-completion/` (`final-stock-*.log`,
`smolmc-pvp_*.log`, `mutation-*.log`, `smolmc-outcomes.tsv`). Only
`crates/sessions/src/vanilla_likeness/combat/` and these docs were
copied back. No production source was changed. Nothing is committed.

## Native PvP continuation, 2026-12-07

### Latest verified state

- This pass added 46 SmolMC PvP cases, 41 stock reference witnesses, and
  one codec self-test. All 41 stock witnesses passed on the latest version
  of their scenarios. The decoder self-test also passed. On SmolMC, all
  46 cases executed. Thirty-two stopped at unsupported weapons and eleven
  at the operator fixture. Three reached the combat assertions and then
  received no AwardStats. The exact named outcomes and first failure
  sites are in `target/vl-recovered/logs/codex-pvp/native-pvp-outcomes.tsv`.
  The latest binary also repeated Piercing I, the stronger repeat spear
  hit, and Riptide player contact. All three passed in 63.57 s. See
  `contact-repeat-stock.log`.
- The native full parity snapshot ran 10,520 registrations in 405.37 s.
  It reported 2,613 passed, 7,702 failed, and 205 opt-in registrations
  ignored by the default runner, with no harness watchdog or deadline
  trips. See `full-parity.log`, `full-parity-failures.tsv`, and
  `full-parity-index.log`. The 14 later spear, bow and mitigation-stat
  registrations ran separately in `native-named.log`, `final-stock.log`,
  and `mitigation-stats.log`. The final build lists 10,534 parity tests
  including 1,380 combat registrations. These are two different snapshots.
- The new source is in the working tree and remains unstaged. This pass
  touched only the test suite and its documentation. The only temporary
  production edit was in the restored isolated cooldown mutation copy.
- Next priorities are matching Quick Charge and tipped/firework ammo
  contracts, spear vehicle/dismount and moving-opponent interactions,
  scored kills and named/indirect deaths, and a stock driver for exact
  player-tick boundaries. See the [combat inventory](areas/combat.md#remaining-pvp-work)
  for the detailed open branches and the masks on existing tests.

### Work and source evidence

- Resumed the imported batch 27 tree on macOS. The unsharded crate compiled
  using `CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0` and the normal
  optimized-geometry test runner, with all module registrations enabled.
  The inherited combat run executed 1,261 SmolMC cases, with 492 passes,
  769 failures, and 32 separate stock-only witnesses filtered by `#[ignore]`.
  It took 73.90 seconds. See `compile.log` and `baseline-combat.log` under
  `target/vl-recovered/logs/codex-pvp/`. This removes the previous inability
  to compile the full tree. The rest of the suite still needs execution.
- Added crossbow load and shot cases for shield deflection, one-player
  hits, Piercing I–IV, the disabled PvP rule, and early release. Added the
  charged projectile template codec and a nested component self-test.
  The first stock run exposed an author timing error. `TickRateManager`
  leaves players ticking while frozen, so the shared scenario verifies a
  completed load and the test that asserts ten ticks runs in virtual time.
  `crossbow-stock-initial.log` preserves the initial failures. All seven
  revised witnesses passed in 174.70 s in `crossbow-stock-revised.log`.
  A later Multishot case checks three independent arrow templates, the
  intangible component on both side copies, and three distinct target hits.
  Stock passed after correcting the harness codec for the anonymous NBT
  compound on `intangible_projectile`. See `multishot-stock-revised.log`.
- Added typed damage totals, shield-block statistics, kill/death counts,
  and dirty-stat consumption via the actual RequestStats packet. Added
  death-message routing for four team visibility modes and the global
  show-death-messages rule, with a real three-strike kill. SmolMC received
  both tested strike outcomes but sent no AwardStats. Crossbow tests are
  blocked at item setup and team tests at the operator gate. See
  `new-smol.log` for exact test names and first failures. The codec guard
  passed. All seven stock witnesses passed in 145.38 s in
  `statistics-visibility-stock.log`. The new cases still await independent review.
- Added sustained wooden-spear contacts. Four stock witnesses passed in
  70.83 s, covering both sides of the relative-speed threshold, release,
  and PvP protection. The exact windup cases use virtual time and stop on
  the unsupported spear prerequisite. Logs `kinetic-stock.log` and
  `kinetic-smol.log`. Riptide covers all three activation levels, dry
  rejection and player contact with both PvP settings. All six Riptide
  witnesses passed in `riptide-multishot-stock.log`; the corrected
  Multishot witness has its own later log. The first wet-spin observation
  failed before the fixture observed the spin packet. Preserve
  `riptide-stock-initial.log` with the corrected run.
- All eight mace cases passed on stock, including Breach I–IV, Density I/V,
  and the grounded and falling Wind Burst controls. Both team arrow cases
  passed on stock and distinguished collision filtering from shield
  deflection. See `mace-stock.log` and `team-projectiles-stock.log`.
- Flame I preserves its arrow fire flag, ignites an exposed player, and
  leaves protected or shielded targets unlit. Infinity preserves plain
  ammo while launching and wearing the bow. The same-target spear cooldown
  prevents a stronger early repeat and lets it act later. All passed on
  stock in `final-stock.log`. The stock mitigation stats witness verifies
  separate resisted, absorbed and actual-damage amounts.
- The unsharded combat recheck before the final candidate additions
  selected 1,347 registrations including the charged projectile self-test. It
  recorded 493 passes, 797 failures and 57 stock-only registrations in
  75.12 seconds. Explicit comparison of all 1,293 inherited combat
  outcomes found zero flips. See `current-combat.log` and
  `combat-baseline-changes.tsv`. All eight inherited projectile outcomes
  also matched after the final bow harness changes, in `native-named.log`.
- The bundled Java runtime verified the exact wooden-spear limits and
  thresholds, relevant statistics registry IDs, and network NBT encoding
  for intangible arrows. See `PvpSourceProbe.java` and `source-probe.log`
  under the native PvP logs. The first probe stopped without initializing
  item components; the final probe creates the vanilla registry lookup.
- Mutation evidence is in `mutation-*.log`. Both exact cooldown baselines
  passed. Changing the damage eligibility boundary from 10 ticks to 9 in
  `${VL_WORK_DIR:-/tmp/vl-work}/pvp-cooldown.XIOa7s` made the 9-tick case fail at health
  18 instead of 19. The 10-tick control still passed. The isolated source
  was restored and the main production file remained byte-identical.
- Build and rerun using the commands below. Use one stock worker. Tests
  added in this section are under `combat::{pvp_crossbow,pvp_statistics,
  pvp_death_visibility,pvp_kinetic,pvp_riptide,pvp_mace,pvp_team_projectiles,
  pvp_projectiles}`. All production mechanics remain unchanged.

```sh
export CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0
scripts/vanilla_likeness/test.sh vanilla_likeness::combat:: --offline --locked -- --test-threads=8
scripts/vanilla_likeness/test.sh vanilla_likeness::combat::pvp_crossbow --offline --locked -- --ignored --test-threads=1
scripts/vanilla_likeness/test.sh vanilla_likeness::combat::pvp_statistics --offline --locked -- --ignored --test-threads=1
scripts/vanilla_likeness/test.sh vanilla_likeness::combat::pvp_death_visibility --offline --locked -- --ignored --test-threads=1
scripts/vanilla_likeness/test.sh vanilla_likeness::combat::pvp_kinetic --offline --locked -- --ignored --test-threads=1
scripts/vanilla_likeness/test.sh vanilla_likeness::combat::pvp_riptide --offline --locked -- --ignored --test-threads=1
```

## PvP priority continuation checkpoint — batches 18–27 (2026-12-07)

Resume from this checkpoint, not the historical sections below. Original archive +
batch17 delta reconstructed after runtime reset. All 92 outer bundle checksums,
121 locked dependency checksums verified. Exact pinned Rust 1.99.1, JDK25,
stock 26.3. Main `/mnt/data/pvp-work`, isolated registration-only shard
`/mnt/data/pvp-shard`, mutant `/mnt/data/pvp-mut`, env `pvp-logs/env.sh`.
All 81 original production files unchanged (verified during packaging). No
approved behavioral assertions edited. New candidates remain Awaiting independent
validation; no distinct reviewer was available. Stock runs and cross-checks of
row generation are not independent approval. Previous whole-suite build OOM
(4 GiB cap); full combat module is compiled together, with only selected block and
item modules included in the shard. Do not infer a full-tree registration count.

### Latest targeted execution (named logs and ledger)

| Batch/module | SmolMC pass | Candidate mismatch | Blocked prereq | Stock final pass/total |
|---|---:|---:|---:|---:|
| 18 pvp_layers |95|63|0|9/9|
| 19 pvp_breaks |33|71|81|6/6|
| 20 pvp_selection |17|35|30|2/2|
| 21 pumpkin_carve |0|0|52|3/3|
| 22 pvp_projectiles |2|3|0|3/3|
| 23 pvp_spear |0|0|35|3/3|
| 24 pvp_shield_tools |46|42|66|6/6|
| 25 copper_wax |0|0|132|3/3|
| 25 entity_merge_matrix |19|3|0|3/3|
| 26 pvp_teams |0|0|7|3/3|
| 27 entity_merge_matrix larger-second exact stock witness |—|—|—|1/1|

All main rows executed: 832 (626 combat, 184 block, 22 item), 212 pass,
217 candidate mismatches, 403 blocked prerequisites. Final new stock results: 42/42 passed (initial candidate failures separately preserved). See `target/vl-recovered/logs/chatgpt-pvp/pvp-new-outcomes.tsv`
and `.json`: named outcome, exact first panic location/message/actual and expected
where logged, category, mask, source methods, stock/approval/mutation statuses,
reproduction filter. `fullcombat-named-outcomes.tsv` is a separate historical
integrated run, not added to those targeted counts. `fullcombat.log` contains
1,123 registered combat tests, 446 passed, 654 failed, 23 stock-only ignored in
237.03s (batch23 binary before candidate spear revision and batches24/26).
Latest shard with full combat and selected block/item modules built at 1,640
registrations (batch25 list), not a full authoritative count. Final batch27 shard compiled with 1,641 registrations (including non-parity production unit tests); final stock larger-second witness passed.

### Important findings and masks

- Batch18: 30 absorption metadata mismatches (later wear masked), five exact
  float HP mismatches, 14 fist shield wear (expected0 observed2), 14 blocked
  sword wear (expected0 observed1). See pvp_layers rows/stock. Possible production
  locations `replication/combat.rs::damage_target/try_block_shield`,
  `effects.rs::resistance_multiplier`. No fixes applied.
- Batch19: 81 item fixture blocks; nine breaking-hit health mismatches
  (wood/stone/iron axe); 62 missing self break events (observer notification
  masked). Batch20: 30 unsupported items, 12 invalid hotbar slot disconnects,
  23 HP mismatches (20 damaged-component switches reset charge; three pristine
  axes differ); later wear masked. Source: Player.tick/itemAttackInteraction,
  ServerGamePacketListenerImpl.handleSetCarriedItem, ItemStack.isSameItem.
- Batch21: 52 unsupported pumpkin block fixtures. Initial stock0/3 due to new
  candidate's sound identifier lookup, revised local normalization only; stock
  3/3 and repeated Smol fixture failures. Exact carving state, wear, seeds and
  sound still masked on SmolMC. Do not classify as carving defect.
- Batch22: real bow draw/launch, stationary two-player collision, catch wall,
  typed arrow IDs, shield and PvP gate. 2 shield cases pass; PvP-disabled arrow
  damages player (13 rather than20); disabled shield arrow absent at catch wall;
  enabled damage direct ID uses shooter rather than projectile. Later lodged
  arrow/hit-marker/removal assertions masked by first failure as applicable.
- Batch23: 35 spear cases blocked at unsupported item. Initial stock0/3 was an
  author error: LivingEntity.stabAttack is overridden by Player.stabAttack,
  which calls itemAttackInteraction -> ItemStack.hurtEnemy -> postHurtEnemy,
  charging one durability point. Candidate corrected to 1; original contract
  damage_types_deep::spear_stab_action_deals_spear_damage_and_wears_durability
  untouched. Revised stock3/3; 35 fixture blocks repeated. Explicit reach/wall
  controls and normal Attack vs Player Action stab packet covered.
- Batch24: 70 source-derived tool/hand rows, separate wear and disable tests
  (140), 14 axe cooldown lifecycle tests. 66 unsupported item fixtures,
  24 candidate mismatches at required positive block sound after full block health,
  18 shield threshold/floor wear mismatches. Later cooldown/expiry/re-use
  masked where earlier sound fails. Lifecycle stock diamond offhand verified.
- Batch25: 44 source-derived copper mappings × survival, creative, occupied
  already-waxed rejection then positive =132. All blocked unsupported honeycomb
  before block interaction. Door/chest/trapdoor/statue fixtures deferred.
  Item merge matrix22: 19 pass, three larger-second survivor ID discrepancies
  (stone, egg, pearl) after exact combined count. Removal notification and
  actor/observer agreement masked. Negative cases check contact before asserting
  no merge; cap1/16/64. Stock opposite-order, over-cap, and dedicated larger-second witnesses all pass.
- Batch26: seven team relationships/gate/sweep tests stop at operator grant
  prerequisite (PRM-01), not evidence of team combat defects. Stock console
  commands verified via feedback; subsequent gates and membership transitions
  must be evaluated from named stock outcomes, not assumed.

### Isolated mutation and cross-check

Exact baseline target `vanilla_likeness::combat::pvp_layers::layer_iron_res_1`
passed; exact baseline control `...::layer_iron_res_0` passed. Mutation isolated
`gameplay.rs` removed resistance multiplication, `mutation-build.exit=0`;
target failed expected16.976 actual16.220001; exact control passed. Main and clean
shard unchanged SHA256 32735a19c0f9afed046c07afdfc8e3c2477bfa375b5f8ce692fe1066c6f08974;
mutant differs. Exact selected-test count1 in all four logs. Patch/hash evidence
in `resistance-mutation.patch`, `mutation-*.log`, `mutation-hashes-*.txt`.
Static cross-check (without executing row generators) confirms 185 break, 82
selection, 52 pumpkin, 70 shield tool/hand, 44 wax mappings. This is author-side
cross-check, not separate reviewer approval. Earlier initial candidate stock
failures preserved (pumpkin lookup, spear dynamic dispatch).

### Reproduction and scope

In offline environment: `source /mnt/data/pvp-logs/env.sh`; from shard:
`cargo test --offline --locked -p smolmc-sessions --features vanilla-likeness
--no-run --config 'profile.dev.package.smolmc-world.opt-level=2' --config
'profile.dev.package.smolmc-chunks.opt-level=2'` (one line). Use actual test binary
from compiler output, run `<binary> <exact-name> --exact --test-threads=1`, add
`--ignored` for stock tests. Use `current-shard-registration.patch` only in a
separate copy (registration-only). Never apply it to authoritative tree.
Stock Java and Rust compilation sequential, one cargo job, debug symbols off.
`pvp-ledger.py` validates named outcomes against test runner summary (including
ignored), not list minus failure. Source cross-check and batch wrapper scripts
are in logs; historical paths are intentional. Rebuild full tree on higher-memory
host and reconcile named outcomes; do not confuse integrated older run with
latest targeted run.

### Next PvP, block and item work — not exhaustive completion

1. PvP crossbow piercing: `LivingEntity.applyItemBlocking` returns 0 blocked
   damage for `AbstractArrow.getPierceLevel()>0`; `AbstractArrow.onHitEntity`
   tracks ignored IDs and piercing limit, and normal stuck-arrow/removed-arrow
   behavior differs. Need strict CHARGED_PROJECTILES stack component decoder,
   verify actual ammo and charged state, real load/release, multiple targets,
   shield pierce, direct IDs, nonpiercing positive control. Do not bypass missing
   decoder or operator/enchantment precondition. Existing deep crossbow test
   does not cover these interactions. `KineticWeapon` ongoing use thresholds,
   repeat-target timing and cancellation; trident riptide, mace with enchantments,
   projectile enchantment combinations and team death visibility; deterministic
   real player tick timing; stat/advancement assertions. Existing totem, mace,
   trident, enchantment candidates need strict stock and independent re-review,
   not duplication or broad approval. Teams are only partially covered.
2. Blocks: multi-block copper door/chest/trapdoor/statue/sign waxing, axe wax-off
   and weathering interactions, compound state placement/neighbor updates,
   scheduled/random and block-entity interactions, remaining generated state and
   drop branches. Items: metadata-preserving pickup/merge components, owner,
   pickup delay/age minimum, despawn, stack equality, consumable and use lifecycle,
   every remaining component and equipment interaction. Audit against `unz/`
   first, avoid mere count inflation.
3. Independent reviewers unavailable; do not promote any candidate. Mutate
   individual mechanics in isolated shard after baseline exact pass; control
   must execute exactly one matching test. Further mutation coverage pending.
4. Previously inherited stock observer (+2 tick powered-state) and survival
   creative-packet count100 failures remain unresolved. Preserve original
   assertions and historical pressure/fishing evidence (later exact reruns
   passed but initial failures not erased). No authorization to weaken any
   approved contracts.
5. The full authoritative integration build is still outstanding due to the
   prior demonstrated 4 GiB monolith OOM. Sharding is not proof full suite compiles.
   User requested prioritizing PvP but neither PvP nor block/item coverage is
   exhaustively established; this checkpoint is an executable increment.

## PvP priority checkpoint — batches 18–19 (2026-12-07)

Reconstructed batch17 source from original archive + cumulative patch, after runtime reset.
Verified 92 bundle hashes and all 121 locked dependency archives; pinned Rust 1.99.1,
Java25, stock 26.3 runtime installed separately. Main tree `/mnt/data/pvp-work`;
isolated registration-only `/mnt/data/pvp-shard`; env `/mnt/data/pvp-logs/env.sh`.
Reproduction: `source /mnt/data/pvp-logs/env.sh; cd /mnt/data/pvp-shard; cargo test
--offline --locked -p smolmc-sessions --features vanilla-likeness --no-run --config
'profile.dev.package.smolmc-world.opt-level=2' --config
'profile.dev.package.smolmc-chunks.opt-level=2'` (one line). Use executable path
from cargo output. No full-tree registration count inferred. Evidence in
`target/vl-recovered/logs/chatgpt-pvp/` in delta archive.

Batch18: `combat/pvp_layers.rs` + row includes; 158 main +9 stock. Build exit0
20.44s; named main95 pass/63 fail 83.71s; all9 stock pass 233.21s. 30 absorption
metadata mismatches (wear checks masked),5 exact float HP (later checks masked),
14 fist shield wear (expected0 got2),14 blocked sword wear (expected0 got1).
Source `Player.attack/actuallyHurt`, `LivingEntity.getDamageAfterArmorAbsorb/
getDamageAfterMagicAbsorb/doHurtEquipment/applyItemBlocking`, `BlocksAttacks`,
`Items.SHIELD`, `MobEffects`, `ArmorMaterials`, `AbsorptionMobEffect`.
Production investigation: `replication/combat.rs::damage_target` lacks direct
route's absorption metadata sync, `try_block_shield` applies ceil+1 regardless
of threshold and returns true (successful attack); `effects.rs::resistance_multiplier`
uses different arithmetic from vanilla multiply then divide. Hypotheses, not fixes.
Batch19 `combat/pvp_breaks.rs` + generated rows + `pvp_break_derive.py`: 185 main
+6 stock, build exit0 20.84s. Main33 pass/152 fail 94.47s:81 missing item fixtures,
9 breaking-hit HP mismatches,62 missing self break events (observer masked).
Stock6/6 passed,159.01s. Source `ArmorType`, `ArmorMaterials`,
`Items`, `ToolMaterial`, `LivingEntity.doHurtEquipment`, `ItemStack.hurtAndBreak`,
`onEquippedItemBroken`, `Player.itemAttackInteraction`. All new candidates awaiting
independent approval; separate reviewer unavailable. No approved contracts changed.
Original unresolved stock observer and count100 cases remain open. PvP coverage
not exhaustive. Batch20 selection (82 main+2 stock), batch21 pumpkin (52 main+3 stock)
compiled with full existing combat module enabled, 26.29s, 1,077 combat registrations.
Selection17 pass/65 fail:30 missing item fixtures,12 invalid slots disconnect,
23 health mismatches (20 damaged-component resets;3 pristine axe values), wear masked.
Pumpkin0/52; all missing pumpkin block fixture, all carve behavior masked.
Selection stock and pumpkin stock in progress at this checkpoint. Source:
Player.tick, ItemStack.matches/isSameItem, handleSetCarriedItem;
PumpkinBlock.useItemOn, Direction.fromYRot, ItemStack.hurtAndBreak,
loot_table/carve/pumpkin.json. Full combat shard compilation succeeded, no full-tree
count or execution asserted. Next projectile PvP, isolated mutation, full combat execution.

## COVERAGE CONTINUATION CHECKPOINT — batch 17 isolated execution; full build OOM

Last successful full-tree compile: batch16, 9,541 registered parity tests
(9,667 whole crate). Batch17 adds 26 main +5 stock registrations in source,
NOT a verified new monolithic count. Both ordinary one-job build and
`cargo rustc --profile test --lib -- -C codegen-units=512` were SIGKILLed;
cgroup `memory.max=4294967296`, `oom_kill` advanced from 2 to 4 over the
continuation. Java stopped during each build. Batch15 earlier one-job retry
succeeded; batch17 two single-job failures persisted. Last batch16 binary
`smolmc_sessions-f769cce78a7bebfb` remains intact. Full integration blocked.

Isolated `/mnt/data/test-shard17` only changes test module registration
(see `batch17-shard-registration.patch`), NOT production or authoritative
working tree. `cargo rustc --profile test --lib -- -C codegen-units=128`
compiled both initial and revised candidate (17.65/17.59s). Shard binary
`smolmc_sessions-d46bb17ce6093281`, 37 parity registrations (31 new +6
other, 163 whole crate). Initial main 26 failed on unrelated ping gate;
12 over-cap cases had reached negative inventory check but masked at-cap
positive control; 6 empty-count cases reached inventory checks; 8 invalid
count packets never injected. Revised only NEW candidate to use fresh full
inventory responses as liveness (existing ping contract unchanged).
Revised main: 18 pass (12 over-cap,6 empty-count),8 candidate disconnect
mismatch (connected, no decode error; reason/closure/peer response masked).
Stock revised4/5, matching initial4/5. Count100 survival slot36 remains
connected through five world steps; max signed positive creative drop
passes exact genericReason + closure + peer response. Both logs retained.
Do not label count100 survival a confirmed production defect. Next isolate
count vs mode vs slot with crossed stock variants (100 creative, MAX survival,
100 drop, MAX set) and inspect decoder and actual stock packet trace; do not
weaken contract on unexplained mismatch. Source: ItemStack.MAP_CODEC
intRange(1,99), createOptionalStreamCodec (<=0 empty), validatedStreamCodec,
ServerboundSetCreativeModeSlotPacket, handler, Connection.exceptionCaught.

Latest cumulative continuation: 494 full-build additions (459 main,
35 stock); 31 additional shard registrations (26 main,5 stock). Main final
observations on these 485 new cases: 98 pass,105 earlier candidate
mismatches +8 unresolved count disconnect failures,274 fixture-blocked.
39/40 new stock cases passed, one unresolved. No full-tree rerun at this
size. Historical monolithic ledger batch16 from82 complete named runs:
9,541 registered; 2,502 last-observed passes,7,038 failures,1 ignored-only.
Separate shard ledger preserves original/revised runs; not merged as full
registration. Independent reviewer absent. All new contracts Awaiting
independent validation. Isolated shared table mutation killed with green
exact control. No approved contracts modified; no production changes.

Resume with more available RAM for full build (8 GiB suggested starting
point, not measured requirement), or explicit isolated test sharding with
complete integration deferred; never drop tests from authoritative suite.
`source /mnt/data/offline-env.sh; export CARGO_BUILD_JOBS=1` then run the
recorded `build17.sh` command from `/mnt/data/offline-build` after syncing
new test source. `build17-shard-revised.sh` and `run-batch17-shard-revised.sh`
record exact isolated reproduction. The original three stock issues are
not silently closed: plate/fishing diagnostics and inherited reruns pass,
observer isolated placement diagnostic passes but inherited idle baseline
still fails (batch8, no powered observation reached). Preserve all contracts.
Pending: complete independent review, resolve both inherited observer and
new count100 stock fixture/contract discrepancies; extend isolated mutation
validation, missing prerequisites, masked drain/cost/sound branches, remaining
vanilla source survey and full run. Exhaustive completion NOT established.

## COVERAGE CONTINUATION CHECKPOINT — batch 16 executed / batch 17 building

Batch16 full offline compile exit0 (1m23s, one job), 9,541 parity tests.
All 138 compost main cases blocked at unsupported composter state; no
interaction assertions reached. Seven stock counterparts pass, including
exact +20 world-tick readiness, extraction, partial random branch and
creative cost exemption. Waterlog 18 main: 12 unsupported dry state,
4 actor wet-state mismatch (stairs, fence, lantern), 2 slabs reach successful
wet state/witness, exact empty bucket and witness sound, then fail actor
exclusion. Drain and stray-fluid checks masked in all 18. Stock3/3.
Source cross-check `audit_batch15_16.py`: 45 legal slot mappings, all 122
compost item/provider rows (low50, low_medium11, medium47, medium_high12,
always_add_one2); separate row derivation, NOT independent reviewer approval.
Batch17 now building `items/creative_count_matrix.rs`: 26 main cases and
5 stock counterparts. Explicit codec count 1..99 vs handler item cap;
nonpositive raw count (no item/patch), creative/survival clear, >99 codec
exception and peer liveness. Do not modify original hands contract.
Next: execute batch17 and stock, resolve any new candidate fixture issues,
continue uncovered behavior; one-job sequential builds and Java. All Awaiting
independent validation; original 81 production files unchanged per packaging.

## COVERAGE CONTINUATION CHECKPOINT — batch 15 executed / batch 16 building

Batch15 first build SIGKILL at cgroup 4GiB, prior binary intact; retry
`CARGO_BUILD_JOBS=1` succeeds (1m30s). 9,375 registrations (9,501 whole
crate). Creative slot matrix 48/52 pass; four grid slots 1..4 reject legal
creative write, masking replace/clear and later survival-clear tests. All six
stock cases pass, including grid1 and negative signed minimum. Spyglass
10/10 blocked missing item fixture, all lifecycle checks masked; all three
stock cases pass. Sheep isolated rejection 8/8 pass, stock2/2 (same dye and
sheared sheep), unblocks previous masked checks. No original contracts changed.
Batch16 adds 122 source-derived first-layer compostable rows, 13 partial
provider cases, 3 ready/extract scenarios plus 7 stock counterparts; 18 bucket
waterlog/drain cases across distinct classes (including lit candle/campfires)
plus 3 stock. Compiling build16.sh with one job; `compost_derive.py` reads exact
Items registrations, ItemIds/BlockItemIds, and provider JSON. Random provider
outcome restricted to 0/1 only; no distribution claim. Remaining: execute
batch16, source cross-check, separate main/stock masks, continued new branches.
Independent reviewer unavailable; all Awaiting independent validation.

## COVERAGE CONTINUATION CHECKPOINT — batch 14 executed / batch 15 building

Batch14: 9,294 registered (9,420 whole crate). Ten result-exclusion cases:
6 pass, 4 descending non-full mismatch; all 2 stock pass. All 64 sheep-dye
cases reached exact color and cost assertions but failed witness entity-bound
sound: positional packet seen. Actor exclusion and same-color retry masked.
All 4 stock dye cases pass (85.02s). Production husbandry sends positional
`livestock_sound`; no changes. Exact original table mutation target/control
both pass. Isolated `inventory::pickup_all` full-stack pass removal detected
(target slot39 remains64 rather than6), control passes; main and original
hashes identical. Logs `table-{original,mutant}-*.log`, patch, hash files.
Batch15: 52 creative slot cases +6 stock (45 valid slots, 4 invalid nonnegative,
3 negative drop); 10 spyglass lifecycle +3 stock; 8 isolated same-color/sheared
rejections +2 stock. Compiling build15.sh. Source references: handler, InventoryMenu,
Slot, Inventory, LivingEntity.drop; SpyglassItem, ItemUtils, LivingEntity release
and stop, Player.playSound; DyeItem and Sheep.shear. All Awaiting independent
validation. No production changes. Next: execute batch15, verify stock, continue
new source branches; update ledger, defects, coverage, mutation records.

## COVERAGE CONTINUATION CHECKPOINT — batch 13 executed / batch 14 building

Batch13 registration 9,214 (9,340 whole crate). 45 main table collection cases:
18 pass, 27 mismatch, zero fixture blocks. 3 ascending occupied-gate cases
collected despite occupied clicked slot (positive collection masked); 24
nonzero-button non-full-cursor cases left grid/inventory unchanged instead of
collecting; cursor check after slot mismatch masked. All four stock cases pass
(82.38 s), including signed negative button and occupied gate. Source:
AbstractContainerMenu.doClick PICKUP_ALL, CraftingMenu and Slot.safeTake.
New batch14: 10 table-result exclusion cases plus 2 stock reps (oak planks
output must not be collected), 64 sheep dye cases + 4 stock reps (all dye IDs,
main/off hand, survival/creative, cost, metadata, observer sound and retry).
Compiling with build14.sh. Static row cross-check: 37 pot mappings, 111 pot
rows, 45 table collection arithmetic rows, 64 dye ID/hand/mode rows, using
scripts/vanilla_likeness/audit_batch12_14.py; NOT independent reviewer approval.
Next: complete batch14 targeted stock and main; isolated shared pickup helper
mutation with exact passing controls; sheared sheep and other uncovered
branches. All candidates Awaiting independent validation. No production changes.

## COVERAGE CONTINUATION CHECKPOINT — batch 12 executed / batch 13 building

Batch12 compiled registration 9,165 (9,291 whole crate). All 114 new main
cases blocked by fixtures (44 cannot represent plant item, 70 cannot represent
flower pot or potted state); all interaction, exact-state, inventory and
positive-control assertions masked. All four exact stock representatives pass
(71.94 s); this is not independent approval of other rows. Logs and exit files
in continuation-evidence. Batch13 shared crafting-table collection matrix now
compiling; no results claimed. Continue additional source-derived scenarios
while compiling; run main then stock sequentially. No production changes.

## COVERAGE CONTINUATION CHECKPOINT — batch 12 compiled / batch 13 authoring

Batch12: potted_matrix.rs, generated stable potted rows (37 registered plant
pairs × insertion/removal/occupied rejection), three creative cases and four
stock representatives. Source: Blocks.java, FlowerPotBlock.useItemOn and
useWithoutItem, ItemStack.consume, Inventory.add. Eyeblossoms deferred because
random environment transitions need controlled fixtures. First compile failed
E0521 (scenario plant lifetime); corrected to static; second build exit 0.
Targeted main/stock run launched with run-batch12.sh; no outcomes claimed yet.
Batch13: table_collection.rs + rows, 45 main cases, four stock reps; shared
3x3 collection path, explicit exact layout, empty/occupied gate, signed
button scan, cap and two-pass priority. Awaiting compilation/execution. Both
new modules Awaiting independent validation; no independent reviewer tool
available. Next: finish batch12 stock before batch13 compile, audit both sets,
run isolated mutation if passing table target/control; continue coverage.
No production modifications.

## COVERAGE CONTINUATION CHECKPOINT — batch 11 executed and audited

Latest source tree registers 9,047 parity tests (9,173 whole-crate), compiled
successfully with pinned offline Rust, locked crates. 30 new SmolMC clone
rows: 15 survival pass, 15 creative fail at authoritative cursor mismatch
(mode and response prerequisites pass); 4/4 stock representatives pass.
Invalid motion candidate missing freeze corrected; all 16 stock rows pass in
one group, all 16 SmolMC rows fail at absent disconnect, masking reason/close.
Source audit and direct row cross-checks in SOURCE_AUDIT_CONTINUATION.md,
`audit_inventory_rows.py`, `audit_generated_rows.py`; no independent reviewer
available and all candidates remain Awaiting independent validation.
Pickup mutation first attempt targeted wrong shared container helper and
survived (not negative validation); second targets window-0 `Inventory::transact`
kind=6 capacity gate, exact target fails as intended, exact under-cap control
passes, original exact target/control green, source hashes unchanged.
Historical ledger batch11 aggregates 64 completed named runs: 2387 last-observed
passes, 6659 failures, 1 ignored-only, no full latest suite run. Report selftests
9/9. All runtime evidence under /mnt/data/continuation-evidence; reproduce with
build11.sh, run-batch11.sh, run-pickup-personal-mutation.sh. No active tests,
Rust or Java processes at checkpoint. Production unchanged. Inherited stock
plate/fishing intermittent (reruns pass), observer failed initial idle setup;
no unauthorized established-contract changes. Next independent-review queue,
container pickup-all shared helper, cake comparator/live control, waterlogged
candle/lighting/sound, and remaining source coverage. No exhaustive completion
or approval claimed.

## COVERAGE CONTINUATION CHECKPOINT — batch 11 source audit / build

User reiterated `unz/` as absolute source authority and independent validation
requirement. Re-read exact vanilla source for drag, pickup-all, shield selection,
XP, invalid motion, and clone. See SOURCE_AUDIT_CONTINUATION.md. No independent
reviewer tool available; none approved, no claims of independent approval.
Stock invalid motion batch10 timeout explicitly caused by missing tick freeze;
new candidate setup corrected, original behavioral assertions unchanged. Added
30 clone matrix cases plus 4 stock representatives, signed buttons and item
caps, explicit mode and fresh authoritative response prerequisite. Batch11
build launched (build11.sh), no outcomes claimed yet. Main production untouched.
Next: targeted compilation/execution, stock rerun, isolated pickup mutation,
independent reviewer queue. Evidence in /mnt/data/continuation-evidence.

## COVERAGE CONTINUATION CHECKPOINT — batch 10 executed (2026-12-07 06:31 UTC)

Recovered after interruption: no active Rust/Java/test process. Batch10 build
completed in 68s. List contains 9,013 vanilla-likeness registrations (9,139
whole-crate tests). XP: 27 SmolMC cases blocked by missing operator grant;
all downstream XP checks masked; sequential stock group passed. Invalid motion:
16 SmolMC cases did not observe exact invalid-movement disconnect within three
ticks; stock group blocked by reference `tick step 1` console timeout (20s),
then cleanup mutex poison/broken pipe; do not infer stock behavioral failure
or success. Shield diagnostic rerun: 10 pass, 8 fail at actor connection EOF
before downstream tracking/flags assertions; stock representatives 4/4 pass.
Exact outputs and exit codes under continuation-evidence, batch10-list.txt.
No full expanded-suite run; latest structured ledger remains batch8, so use
batch9/10 logs directly. Pickup mutation prepared but execution not verified.
No independent reviewers; new contracts Awaiting independent validation.
Next: investigate stock tick timeout and invalid motion separately, run isolated
pickup mutation, refresh ledger and continue source-grounded coverage. No
production gameplay changes authorized.

## COVERAGE CONTINUATION CHECKPOINT — batch 9 complete / batch 10 (2026-12-07 06:24 UTC)

Batch 9 stock: note instrument corrected namespace filter 4/4; shield active-use
4/4. Main note rerun 544 fixture blocked. Shield 10 pass, 8 lost tracking after
invalid slot; candidate diagnostic adds connection health check before tracking
assertion, awaiting batch10 rerun. Original and unaffected pickup mutation
controls both exact pass. Batch10 adds 27 XP and 16 invalid motion cases, two
stock groups; current compiling. No results claimed. Stock motion tests cover
NaN position and nonfinite rotations only; infinite positions are clamped in
vanilla and intentionally separate. Continue mutation build after stock exits.
No independent reviewers; all new contracts Awaiting independent validation.

## COVERAGE CONTINUATION CHECKPOINT — batch 9 target results (2026-12-07 06:22 UTC)

Batch 9 targeted shield selection: 10 passed, 8 invalid selection cases failed
because witness no longer tracks actor/flags after verified active shield use.
New candidate now checks actor and witness connection health immediately after
selection, before state assertion, to distinguish disconnect from metadata loss.
Recompile/rerun required for this diagnostic refinement. Corrected note matrix
rerun still 544 blocked fixture cases. Stock batch9 currently in progress;
first invalid-slot stock case passes. XP boundary module still uncompiled.
All five source row generators reproduced their files byte-for-byte. Nine
report-tool regression tests pass. Isolated pickup original target and control
both rerun exact and passed; mutant source prepared, build pending. Latest
compiled list batch9-list.txt, 8,968 names; no latest full suite run. No
production changes. No independent reviewer available.

## COVERAGE CONTINUATION CHECKPOINT — batch 9 compiled / batch 10 authoring (2026-12-07 06:20 UTC)

Batch 9 compiled 8,968 registrations (64s). Active shield-selection matrix 18
SmolMC + 4 stock cases, corrected note candidate rerun underway. Batch 10
authored 27 XP boundary cases and one sequential stock group, source
ExperienceCommand, Player.giveExperiencePoints/Levels and ServerPlayer setters.
Not yet compiled. Isolated pickup mutation copy prepared, original source
hashes recorded; mutation not yet compiled or tested. No sensitivity claim.
Run stock sequentially with compilation. Next: complete batch9, compile and run
batch10, verify isolated pickup capacity mutation, update cumulative ledger.
All new candidates Awaiting independent validation; no production changes.

## COVERAGE CONTINUATION CHECKPOINT — batch 8 / batch 9 (2026-12-07 06:18 UTC)

Batch 8 compiled 8,946 registrations (65s). 544 note cases all blocked by
unrepresentable note-block fixture (later selection, pitch and sound masked).
Stock 1/4 initially passed; audible cases saw no sound because the candidate
filtered only minecraft:-prefixed names but registry lookup is bare. Corrected
new candidate to normalize both, including covered silence filter; rerun pending.
Inherited observer diagnostic reproduced exact original setup and confirms
initial idle baseline failed on both authoritative observer and bulb after two
setup ticks, despite accepted stone placement. Subsequent +1/+2/+4 observations
show no new powered pulse; the controlled idle-verified diagnostic passed.
This localizes an upstream fixture error; do not edit inherited contract
without authorization. Plate and fishing observations retained above.
Batch 9: 18 shield active-use selection/cancellation cases and 4 stock
representatives authored, plus note candidate fix. Compiling. No outcomes
claimed. Next run selected cases and corrected stock note; isolated pickup
mutation with exact original and unaffected control. All Awaiting independent
validation. No production changes.

## COVERAGE CONTINUATION CHECKPOINT — batch 7 and batch 8 authoring (2026-12-07 06:14 UTC)

Batch 7 compiled 8,397 registrations (62s); 470 SmolMC cases ran, 128 passed,
342 failed (275 fixture, 32 exchange, 32 empty-slot positive control, 3 observer
replication). Stock 10/10 passed, including exact witness equipment packets.
Batch 8 candidates authored: 544 note-block cases (500 exact pitch and instrument,
24 head override, 20 covered silence), 4 stock representatives and one separate
stock observer inherited-setup diagnostic. NoteBlockInstrument enum and block
properties mapped by source generator. Compiling. No outcomes yet. Custom-head
sound component remains a gap. All candidates Awaiting independent validation.
Evidence path /mnt/data/continuation-evidence. No production changes.

## COVERAGE CONTINUATION CHECKPOINT — batch 6 / batch 7 authoring (2026-12-07 06:08 UTC)

Batch 6 compiled 7,917 registrations. 32 drop-statistics cases reached their
inventory-drop prerequisite, but no statistics response (later exact map,
accumulation and dirty clearing masked); raw decoder selfcheck passed; stock
3/3. 136 cauldron cases blocked (80 block, 32 glass bottle, 24 powder snow
bucket fixtures); stock 6/6. Exact frog stock rerun passed; scoreboard 28/28
stock cases in batch 5. Inherited exact plate and fishing stock reruns passed;
observer still failed at +2. Separate authoritative probes pass and establish
20 game ticks, actual ground-dependent wear, and accepted placement pulse
respectively. This does not validate or authorize altering inherited contracts.

Batch 7 authored 360 armor/elytra use cases (old empty/same/other, each hand,
survival/creative), 106 restricted gear cases (53 items each hand), four
observer witness cases, ten stock representatives. Source-derived table and
generator in items/equip_use_matrix_rows.rs and scripts/vanilla_likeness/
equip_use_matrix_derive.py. Compiling now; no outcome asserted. All candidates
Awaiting independent validation. Evidence /mnt/data/continuation-evidence.
No production changes. Next: targeted compile/run, stock exact, further
observer diagnosis, isolated pickup-all mutation and source expansion.
The batch7 launch inadvertently reused batch6-build.log filename; its former
successful outcome survives in batch6-list.txt and run logs; preserve new
build output under batch7 after completion.

## COVERAGE CONTINUATION CHECKPOINT — batch 5 (2026-12-07 05:58 UTC)

Batch 4 final stock: candles 4/4, inventory collection 3/3, soil 2/2,
stock diagnostics 3/3. Candles 255/255 blocked by unrepresentable block or item fixture
states (see raw logs; inventory and sound checks masked). Pickup-all 6/30
pass (full-cursor cases only), 24/30 occupied-click gate fails. New separate
positive cases deliberately bypass the gate, not weaken the original candidate.
Stock diagnostics: plate remains powered +19, releases +20; observer
verified placement, idle at +1, powered +2, off +4; bulb follows pulse;
fishing ground flag must agree with authoritative OnGround, wear 2 in revised
probe. Earlier fishing ground disagreement remains real, not a resolved root
cause. Inherited contracts remain unchanged. No independent reviewer available.

Batch 5: compiled 7,739 parity tests (54.52s). Added 24 separate positive
pickup-all cases plus 1 stock; 36 adult animal food-tag/hand cases plus 4 stock;
40 snow-layer replacement/support cases plus 5 stock. Pickup positives 6 pass,
18 fail (partial-first and reverse traversal); full module 12 pass, 42 fail.
Animal 30 fixture failures, 6 food-consumption mismatches (cow/sheep/pig where
representable; consult raw exact IDs), love events and repeat gate masked.
Stock 3/4; frog query Age unavailable because Frog.canBeABaby=false and
AgeableMob.addAdditionalSaveData omits tag; corrected only unapproved new
candidate, rerun pending. Snow 2 pass (layer1 other item replacement), 32
behavioral mismatches, 6 missing support fixtures. Subsequent wear/support
checks masked. Stock snow 5/5 and collection 4/4. Scoreboard stock batch5
running; corrected candidate checks exact red wrapper translation for div0.

Batch 6 candidates authored (not yet compiled): 32 drop-statistics cases +
3 stock + local raw-codec selfcheck, 136 cauldron bucket/bottle dispatch cases
+6 stock, covering exact state, survival/creative inventory exchange, stack
counts, underwater gate, potion component and sound. Source references in
modules. Stat IDs checked against Stats.java declaration order. All Awaiting
independent validation. Next: compile once stock Java exits, run targeted and
stock cases sequentially, record failures, continue source-driven expansion.
Evidence directory `/mnt/data/continuation-evidence`, scripts `build5.sh`,
`run-batch5.sh` and logs. No production edits.

## COVERAGE CONTINUATION CHECKPOINT — batches 3–4 (2026-12-07 UTC)

Batch 3 compiled 7,337 parity cases. Soil transforms 6 passed, 22 transition
mismatches, 2 unsupported fixture states; later wear assertions masked by
transition failures. Stock axe 4/4 passed; stock soil 1/2, covered hoe's
positive control observed stale air-above state. Added one explicit step after
fixture removal in the unapproved candidate; rerun pending. Stock scoreboard
7 sequential cases passed before zero score setup hit the wrong translation
key. CommandResponseTracker NON_ZERO vs ANY explains it; new candidate now
requires multiple success for zero-valued set. Stock pressure plate confirmed
authoritative release +20 (not +19) from frozen activation. Observer diagnostic
failed due test-local nested state lock, now fixed. Fishing diagnostic observed
client grounded flag while authoritative OnGround=0b; new probe now polls
server flag and logs packet/model disagreement, does not modify inherited test.
Isolated drag mutation: original target+control each pass, floor -> ceiling
mutation detects wrong [3,3] vs [2,2] allocation, right drag control passed.
Source hashes match on original and build copies. Evidence: continuation-evidence
batch3 logs, drag-mutation patch/hashes/build/exact logs.

Batch 4: added 255 generated candle transition cases across 17 colors and counts
1–4 (ignite, extinguish, fire charge, stack 1–3) and 4 live stock counterparts;
30 pickup-all boundary cases across two directions, 5 layouts, 3 items and
3 stock counterparts. Both modules compile in 57.00s; targeted and stock runs
started, no outcomes claimed yet. Existing production and approved contracts
unchanged. Candidate revisions only. All awaiting independent review. Exact
build/run scripts and logs in /mnt/data/continuation-evidence. Next: adult
animal feed-tag interactions, inspect remaining stock diagnostics, record masked
checks, then continue coverage by subsystem.

## COVERAGE CONTINUATION CHECKPOINT — batch 2 (2026-12-07 UTC)

Batch 2 built successfully; 7,302 parity registrations (100 added). 96 axe
cases executed: 60 exact transition mismatches; 36 unsupported source states.
All durability and sound assertions masked. Batch 1 cake/score candidates
rerun after corrections: same 21 and 28 failed prerequisites. New generator
`transform_matrix_derive.py` derives all 25 axis-only rules at three axes and
21 propertyless copper rules from 26.3 data. Complex shapes/chests/doors excluded.
Stock sound lookup audit found harness may emit bare registry names or qualified
inline identifiers; new candidate normalizes only the `minecraft:` namespace,
then requires exact identifier, category, position, and one observer packet.
Stock random-tick rule query confirmed before setting. New independent diagnostic
candidates (plate schedule, observer placement, fishing ground/wear) authored;
inherited contracts untouched. Latest candidate corrections and diagnostics
not yet compiled. Evidence `batch2-build.log`, `batch2-list.txt`, `*-batch2.log`.

## COVERAGE CONTINUATION CHECKPOINT — batch 1 (2026-12-07 UTC)

Authoritative tree remains `/mnt/data/recovery`; build copy `/mnt/data/offline-build`.
No production edits or established contract changes. Added cake_matrix (21),
drag_boundaries (36 SmolMC + 3 stock), score_arithmetic (28 + 1 stock), registered
in their respective mod.rs. First offline build passed; 7,202 parity registrations.
First execution: drag 36/36 pass and 3/3 live stock pass; cake 0/21 blocked by
unsupported fixture state; scoreboard 0/28 blocked by operator-grant fixture.
Stock score candidate initially failed reading primitive numeric chat arguments;
new candidate corrected to inspect exact integer NBT wrapper, not flatten text.
Cake full-food rejection now also requires same-fixture hungry positive control.
These two revisions await rebuild and execution. All candidates Awaiting independent
validation. Prior three stock failures unchanged; source investigations ongoing.
Evidence: `/mnt/data/continuation-evidence/` (batch1 build/list and per-module logs).
Use the exact offline build invocation below, then binary filters `cake_matrix`,
`drag_boundaries`, `score_arithmetic`; use `--ignored --test-threads=1` for stock.
No independent reviewer available. Do not count masked assertions as demonstrated
mechanic failures or stock confirmation as independent approval.

## OFFLINE RECOVERY CHECKPOINT — 2026-12-07 UTC (read first)

**Current working tree:** `/mnt/data/recovery`, extracted from the operator's
original source archive; not overwritten by the offline bundle. Build copies
and runtime installation are separate. No production code in the working tree
was modified; no approved contracts were edited by this session. The three
explicitly authorized revisions from the interrupted session are present and
remain Awaiting validation. No commits or destructive Git operations.

### Offline restoration and exact reproduction

- Linux x86_64 Debian 13.3, glibc 2.41, 4 GiB cgroup RAM, 4 CPU quota.
- Operator bundle extracted to `/mnt/data/offline-input`: all 92 outer
  SHA256SUMS entries and all 82 nested Minecraft entries verified. Rust
  component and JDK archive hashes verified; installed Rust/Cargo 1.99.1
  and Temurin JDK 25.0.5.1+2 in `/mnt/data/toolchains/{rust,jdk}`.
- All 121 crate archive hashes match the existing `Cargo.lock`; per-file
  vendor checksum metadata generated. `CARGO_HOME=/mnt/data/offline-cargo/home`
  configured with the vendored source `/mnt/data/offline-cargo/vendor` and
  offline mode. AppleDouble metadata was ignored. `cargo metadata --offline
  --locked --format-version=1` succeeded. No network required.
- Stock server smoke startup, freeze, step 5, shutdown passed.
- `source /mnt/data/offline-env.sh` sets PATH, CARGO_HOME, CARGO_TARGET_DIR,
  2 build jobs, incremental/debug off, VL_REFERENCE_ROOT and VL_JAVA.
  In the isolated `/mnt/data/offline-build`, build using:

  ```sh
  cargo test --offline --locked -p smolmc-sessions --features vanilla-likeness \
    --config 'profile.dev.package.smolmc-world.opt-level=2' \
    --config 'profile.dev.package.smolmc-chunks.opt-level=2' --no-run
  # Use executable printed by Cargo (this environment's path):
  bin=/mnt/data/offline-target/debug/deps/smolmc_sessions-f769cce78a7bebfb
  "$bin" vanilla_likeness:: --list
  "$bin" vanilla_likeness:: --format pretty --test-threads=16
  "$bin" vanilla_likeness::protocol::stock_reference --ignored --format pretty --test-threads=1
  "$bin" vanilla_likeness::protocol::differential --ignored --format pretty --test-threads=1
  "$bin" vanilla_likeness::protocol::air_effects --format pretty --test-threads=2
  "$bin" vanilla_likeness::protocol::air_effects --ignored --format pretty --test-threads=1
  ```

  Use `--exact` and the full stable test name for isolated reruns. On a new
  machine adapt paths and use an independently verified vendor and toolchain.
  The supplied offline wrapper lacks `--locked`; the commands above use it.
  Full run used the pre-air-module binary preserved at
  `/mnt/data/offline-evidence/baseline-test-binary` (not shipped).

### Recovered pre-expansion baseline — actual execution, not approval

| Run | Registered / selected | Passed | Failed | Ignored | Evidence |
| --- | ---: | ---: | ---: | ---: | --- |
| Complete named parity suite | 7103 | 2092 | 4992 | 19 | `full-pretty.log`, `full-failures.tsv` |
| Harness | 30 | 29 | 0 | 1 | `harness.log` |
| Inherited stock_reference | 5 | 3 | 2 | 0 | `stock-reference.log` |
| Inherited differential stock | 13 | 12 | 1 | 0 | `differential-stock.log` |

Full run completed in 560.03 s, exit 101; all 7103 test identities accounted
for, 126 non-parity tests filtered out. Initial four-thread run intentionally
stopped (exit 143), superseded by complete 16-thread run. No cgroup OOM kill
observed. The historical macOS baseline was 5737 registrations; all 3877
historical failure IDs are still registered and failed in this run. The old
terse run cannot identify every previously passing test; do not infer all
pass-to-fail transitions, newly registered IDs or regressions from counts.
See `baseline-failed-id-comparison.json`. Counts are not coverage percentages.

### Authoring / reporting changes in this session

- `scripts/vanilla_likeness/generate_report.py`: schema 2; only explicit named
  outcomes count as pass/fail/ignored, unknown for unexecuted tests; verifies
  libtest summary counts and TSV IDs, source file hashes and complete
  registration coverage; failure classifications are triage hints, not verdicts.
  Historical failure lists without a run log do not imply other tests passed.
  Five regression tests in `test_generate_report.py` passed (including end-to-end partial and historical result accounting). Produced full
  `parity-report.json`, `parity-summary.json`, and interim progress ledgers.
- `catalog_derive.py`, `wave2_catalog_derive.py`: permit `VL_COMPONENT_REPORTS`
  override, fail closed before any generated contract is written if item
  report directory absent/empty. Missing input smoke test returned exit 1 for
  both, with no generated test changes. Partial/mismatched reports remain a
  generator provenance risk; verify complete authoritative report inputs.
- `protocol/air_effects.rs`, registered in `protocol/mod.rs`: five source-grounded
  scenarios, each shared by SmolMC and stock; 10 added registrations (5 stock
  ignored). Exact pinned offline compiler build passed, 7113 registrations.
  SmolMC 0/5 pass, all fail at consecutive air-loss metadata precondition
  (single sample `[290]`); downstream effect assertions not reached.
  Source audit: `replication/combat.rs:652-657` sends air metadata only after
  >=10 difference or cap/zero; `LivingEntity.baseTick` and `ServerEntity`
  dirty-data transmission require observing per-tick air changes on stock.
  Do not relax this precondition merely to turn SmolMC failures green. Separate
  transport cadence from effect semantics in a future independently reviewed
  candidate. Stock results and mutation evidence updated below when finished.
  All new cases Awaiting validation.

### Discrepancies and authoring constraints

- Stock pressure plate release observed +20, expected +19 in existing contract;
  `BasePressurePlateBlock.getPressedTime=20`, packet arrival stamps are not
  necessarily activation tick. Grounded fishing retrieval observed wear 0,
  expected 2; `FishingHook.retrieve` uses current `onGround`, metadata samples
  can be stale while ground flag oscillates. Both INVESTIGATE; no edits.
- Inherited differential observer test stock fails `observer powered at +2t`
  (facing west, powered false). Fixture/player stone placement not verified
  before timing assertion; downstream bulb assertions masked. INVESTIGATE.
- Stock tick freeze does NOT freeze player `doTick` (`TickRateManager` excludes
  players; `ServerGamePacketListenerImpl.tickPlayer`); stock world step stamps
  cannot establish exact player tick counts. New air tests use ordered metadata
  transitions rather than pretend a world step equals a player tick.
- Three previously authorized contract revisions present; individually executed
  drop (observer swing missing after slot refresh), cramming (no damage event
  within 50 ticks), pearl (health damage observed, no expected typed event).
  All fail; independent validation remains outstanding. See per-test logs.
- Concurrent-lighting fluid test fails in isolation; settled timing controls
  passed in full run. `replication/fluids.rs:416-425,485-493` pending/busy retry
  plausible cause, but test torch clicks at x=-2..-8 can exceed reach and lack
  accepted-action and pending-light overlap controls. First torch observed
  t27, not t7. Do not treat as established causal proof of lighting delay;
  build a source-grounded controlled overlap scenario without settle masking.
- Historical mutation logs: 8 target failures, 7 real passing controls;
  `mut-audit-20261206-crit-multiplier.log` control actually selected 0 tests.
  Two additional experiments did not kill target (eat duration, redundant
  sprint guard). Archived logs alone cannot establish baseline pass, applied
  diff, and source isolation; do not silently promote any test to independently
  approved. Current isolated repeat of crit multiplier uses original exact
  target and exact noncritical diamond sword damage control (both 1/1 passed),
  separate `/mnt/data/mutation-crit` and `/mnt/data/mutation-target`; production
  diff only in that copy. Initial mutation compile killed by cgroup OOM while
  Java ran; retry after stock finished with CARGO_BUILD_JOBS=1 passed (64 s).
  The exact original expanded-tree target and control both passed 1/1; mutated
  target failed (health 11.25 vs expected 9.5), unaffected control passed 1/1.
  SHA256 of original `replication/combat.rs` is unchanged in recovery and
  offline-build. Mutation diff, build logs, original and mutant logs preserved.
  This is a verified isolated mutation experiment, not independent approval.
- `block_transformers_derive.py` inherited but output absent and module not
  registered; do not count its advertised 141 cases. Audit data-driven hoe,
  shovel, axe branches, properties, both halves of doors, prerequisites, wear,
  sound recipients before generating/registering. Catalog generation must not
  overwrite approved contracts without authorization.

### Evidence and next actions

Evidence files are in `/mnt/data/offline-evidence/` during this session, and in
`target/vl-recovered/logs/chatgpt-offline/` in the returned delta archive.
The initial full ledger pertains to 7103-test tree; new module is a separate
batch. Generate merged full ledger only after executing a new complete run.

```sh
python scripts/vanilla_likeness/index_failures.py full-pretty.log full-failures.tsv
python scripts/vanilla_likeness/generate_report.py --list-file tests-list.txt \
  --ignored-list ignored-list.txt --run-log full-pretty.log \
  --failures-tsv full-failures.tsv --out parity-report.json --ledger parity-summary.json
(cd scripts/vanilla_likeness && python -m unittest -v test_generate_report)
```

Next: independently review the stock-confirmed new batch and separate air
cadence from effect semantics; diagnose
three inherited stock failures with source and fixture evidence; separate
fluid overlap experiment from quiet/settle; repeat isolated mutations with
exact positive controls and diff provenance; expand generated and hand-written
contracts from source, with simultaneous independent review when available.
No independent subagent reviewer was available during this session. This is
not completion of the exhaustive assignment. Older handoff sections retain
provenance, not current execution status.

## CURRENT ENVIRONMENT CHECKPOINT — 2026-12-06 (America/Toronto)

This checkpoint records only the ChatGPT environment investigation; the prior
checkpoint below is historical evidence, not a verified inventory of this tree.
The uploaded tree is extracted at `/mnt/data/recovery`. No production code or
approved contracts were edited during the environment checks.

- Linux x86_64, Debian 13.3 (trixie), glibc 2.41; GCC 14.2.0, clang,
  ld, pkg-config, OpenSSL 3.5.7 and its development headers are available.
- Cargo and rustc are absent from PATH; Java 21 is installed, not Java 25.
  No `.tools` cache, `.crate` bundle, or Minecraft game JAR was found.
- `/mnt/data` has 30 GB available; cgroup memory limit 4 GiB and CPU quota
  four cores. Start builds with `CARGO_BUILD_JOBS=2`.
- Python localhost TCP bind/listen/connect/send/receive smoke check passed.
- All three offline scripts passed `sh -n`. `offline_setup.sh` ran successfully
  on a synthetic one-crate tar and generated its vendored source and Cargo
  configuration; actual Cargo execution remains unverified. The current lock
  lists 121 registry packages, 8 workspace packages, no Git dependencies; the
  bundler's regex identifies all 121 registry packages.
- Operator asked to supply offline artifacts: Linux-hosted Rust 1.99.1
  (`x86_64-unknown-linux-gnu`), `vendor-crates.tar`, Linux x64 JDK 25, and
  `.tools/mc-26.3/` from `reference_import.sh`. Rust 1.97.0 is only a fallback
  based on historical execution; current code has not been built with it.
- Preserve this recovered source tree. Use a separate build directory and a
  source snapshot made from the recovered tree rather than overwriting it with
  the operator's historical snapshot. Verify crate checksums against Cargo.lock
  and use locked offline resolution before compilation. The existing test
  wrapper does not itself pass `--locked`.
- After installing Rust and setting PATH, run `cargo -V`, `rustc -Vv`, then
  `CARGO_BUILD_JOBS=2 sh scripts/vanilla_likeness/offline_test.sh <build-dir> vanilla_likeness:: --list`
  (with the desired `RUSTUP_TOOLCHAIN` if using rustup). Next run `harness::`
  self-tests and the full suite, preserving logs and exact source provenance.
  Set `VL_REFERENCE_ROOT` or place `.tools` under the build root and set
  `VL_JAVA` to the JDK 25 executable for stock tests.
- No Rust tests, stock tests, or production mutations were executed in this
  environment during these diagnostics. Do not promote any validation status.

## FINAL CHECKPOINT: continuation session, 2026-12-06 23:02 America/Toronto (read first)

Nothing was staged or committed to git; only owned files under
`crates/sessions/src/vanilla_likeness/`, `scripts/vanilla_likeness/`,
`docs/vanilla-likeness/`, and git-ignored `.tools/mc-26.3/` were touched.

### State of every change (including prior checkpoint items now verified)

| Change | Class | Evidence |
|---|---|---|
| Operator and console gates (`grant_operator`, `console`, `command_feedback`, `set_difficulty`) | Candidate | VALIDATION "Operator and console gate conversion"; self-tests mutation-checked |
| Client socket TCP_NODELAY plus Linux QUICKACK | Candidate | **macOS recheck done** (`macos-recheck-world.log`: 41 pass / 109 fail, exact 1-to-1 match with `operator-gates-world-failures.tsv` and Linux 41/109) |
| `worlds.rs` `#[cfg(test)] test_light_pending()` hook (user-authorized 22:07) and `settle()` condition | Candidate | Verified in both macOS full runs; 3 fluid tests newly pass + new 5-tick wave-cadence test passes |
| Strengthened approved contracts `combat::feedback::victim_does_not_receive_own_hurt_sound` and `items::hands::drop_does_not_swing_for_self` | Candidate | Both confirmed on live stock 26.3 (`stock_actor_sounds...`); **finding**: `drop_does_not_swing_for_self` needs `refresh(&s, &a).await;` before reading `slot36` on vanilla (`ServerPlayer.drop` calls `setRemoteSlot`) — pending user authorization |
| Comment & actor-sound audit rebuilds + **live-stock lever fix** | Candidate | Live stock 26.3 confirmed door/trapdoor/hoe SND-01, comparator, button, pressure plate (19 t delta), ENT-08 snowball — and caught that `LeverBlock.useWithoutItem` (line 71) passes `(Player) null`, so `lever.click` IS sent to actor; `blocks::redstone::lever_toggles...` corrected |
| `Stock` Drop stdin-close + `reference_server.py serve` break on `stop` + macOS JDK 25 / `white-list=false` + `reference_import.sh` | Candidate | **Verified**: `reference_import.sh` copied 82 files into `.tools/mc-26.3/`; `standin/dry_run.sh` passed in **6.05 s** (Rust test 2.33 s, down from 62 s); real 26.3 `smoke` passed in 8 s (0.267 s startup) |
| `harness/stock.rs` console fixture helpers + 5 `protocol::stock_reference` live 26.3 differential tests | Candidate | **5/5 passed** against unmodified vanilla 26.3 in 71.03 s (`REFERENCE.md`) |
| Passing-test mutation audit (8 new isolated mutations) | Candidate | **8/8 killed** with green controls in isolated APFS copy (removed): `fluids-delay`, `armor-toughness`, `shield-cooldown`, `regen-interval`, `click-right-ceil`, `sweep-scale`, `crit-sprint-guard`, `crit-multiplier` (`target/vl-recovered/logs/mut-audit-20261206-*.log`) |
| Extended 26.3 stack component codecs (9 codecs + `ItemStackTemplate`), powered-rail propagation test + legal Track B, natural-spawn positive control, water 5-tick cadence test | Candidate | `harness::` 25/25 pass (+1 ignored stand-in); `water_spreads_one_level_every_five_ticks_through_distance_seven` passes; `powered_rail_propagates_8_blocks_and_stops_at_9` stops cleanly at MISSING and is stock-verified |

**Full-suite status (`target/vl-recovered/logs/macos-full-final.log` / `macos-full-final-failures.tsv`):**
`1,854 passed; 3,877 failed; 6 ignored; 0 measured; 126 filtered out; finished in 153.92 s` (5,737 total; zero timeouts, zero deadlock guards).
Baseline comparison before new edits (`macos-full-current.log`: `1,852 / 3,876 / 3` vs `linux-transport-full.log`: `1,849 / 3,874 / 0`) and final delta (`+2` pass, `+1` fail, `+3` ignored) have **zero unexplained flips**.

### Continuation plan (in priority order)

1. **Pending user authorization (3 items in APPROVED modules — not edited):**
   - `items/hands.rs:418-420` (`drop_does_not_swing_for_self`): add `refresh(&s, &a).await;` before reading `a.st().inventory[36]` (live stock 26.3 proved `ServerPlayer.drop` suppresses `ContainerSlot` via `setRemoteSlot`, so without `refresh` the precondition reads stale `10` on vanilla).
   - `entities/ai_deep.rs:634` and `entities/projectiles.rs:244`: remove `is_none_or` fallback on `minecraft:damage_type` registry lookup so a missing registry entry fails instead of accepting any damage type.
2. **Expand stock 26.3 differential ports (`protocol/stock_reference.rs`):** port remaining MISSING-only scenarios (hoppers/dispensers, pistons, repeater lock, redstone torch burnout, villager/zombie conversion, sleep quorum 100%/50%, death-drop collection, campfire 600 t, furnace XP orbs) and consider a shared scenario abstraction across both backends.
3. **Continue passing-test mutation audit:** interleave isolated mutations across the remaining unaudited passing hand-written modules (`combat::cooldown`, `combat::knockback`, `survival::fall`, `survival::fire`, `items::drag`, `items::quick_move`, `items::swap`, `world::persistence`, `entities::ai`).
4. **Open coverage targets:** output XP orb isolation (`AddEntity(experience_orb)`), sleep quorum edge cases, remaining special recipes/components, and an unsettled concurrent-lighting stress check for `FLU-cand`.

### Unresolved uncertainties

- `FLU-cand`: SmolMC delays fixed 5-tick water spread when a lighting job is in flight (`WorldError::Busy` retry in `replication/fluids.rs`). `water_spreads_one_level_every_five_ticks_through_distance_seven` passes because `settle()` waits for `test_light_pending()`; an unsettled concurrent-lighting test is still needed to classify `FLU-cand`.
- `NET-01` (server lacks `TCP_NODELAY`) is a real-time latency issue, invisible to virtual-clock wire tests.
- `FishingHook.onGround()` alternates `true/false` every tick on dry ground in vanilla 26.3 (`FishingHook.java:242-251` + `Entity.java:832-835`) while `FISHING_BOBBER` syncs every 5 ticks; keep `stock.quiet().await` before stepping in stock fishing tests.


## Continue from here

- Work in `$REPO_ROOT`. This is the vanilla 26.3
  parity test assignment. Read `AUTHORING.md` and the relevant paths in
  `unz/`. Preserve valid assertions and report observed deviations. Keep
  production mechanics and other contributors' work out of the edits.
- All work is in the main working tree under
  `crates/sessions/src/vanilla_likeness/` and `docs/vanilla-likeness/`.
  These are still untracked directories. Nothing was staged or committed.
  The surrounding tracked production diffs belong to the preexisting
  workspace. The three Codex auditors used the main tree and their test
  changes are present. The offhand mutation copy is restored. The original
  `${VL_WORK_DIR:-/tmp/vl-work}/` and Kiro backups remain available.
- The first integrated recovery run executed 5,712 tests in 152.93 seconds
  with 1,844 passes, 3,868 failures, and zero ignored. See
  `target/vl-recovered/logs/antigravity-resume-full.log` and its failure TSV.
  The latest full run tested 5,714 cases in 153.16 seconds, with 1,845
  passes, 3,869 failures, zero ignored, and no watchdog, deadlock guard or
  harness deadline trips. Both new codec self-tests passed. The log and
  failure index are `antigravity-resume-rechecked.log` and
  `antigravity-resume-rechecked-failures.tsv`. The six pre-login cases in
  `protocol/handshake.rs` were added afterward and separately ran with two
  passes and four failures in `antigravity-resume-handshake.log`. The
  current tree has 5,720 tests. No single full run includes the last six.
- Session of 2026-12-06 (evening). Run results are in `target/vl-recovered/logs/`
  and VALIDATION.md, "Transport timing" and "Phase 1".
  1. Operator/console conversion is executed and verified. No test calls
     `Service::invoke_command`. `grant_operator`, `console`,
     `command_feedback` and `set_difficulty` are in `harness/mod.rs`; DEFECTS
     PRM-01 has the details. 56 operator stops and 1 console stop. Gate
     predicates have mutation-checked self-tests.
  2. Shared harness fix: the client socket now sets TCP_NODELAY (vanilla) and
     re-arms TCP_QUICKACK on Linux. Before this, tick-exact results depended
     on the host (13 `world::` tests flipped on Linux). Server-side NODELAY is
     missing in production (DEFECTS NET-01).
  3. Corrected `world::generation` void test (vanilla start platform) and the
     `movement_deep` swimming setup (stone in an occupied cell). WLD-10 is
     corrected.
  4. Offline Linux build works: `scripts/vanilla_likeness/offline_bundle.sh`
     (desktop VM or Mac), then `offline_setup.sh` and `offline_test.sh` in a
     cloud shell. The crate cache is `.tools/cargo/registry/cache`. Use a
     separate CARGO_TARGET_DIR for ad-hoc runs while a long run uses the
     binary.
  5. Full Linux run done (`linux-transport-full.log`): 1,849/3,874, with
     only one unexplained flip, an ENV fluid case. Superseded: the
     `test_light_pending` hook was authorized and added (FINAL CHECKPOINT).
  6. Comment and actor-sound audits done (VALIDATION, "Unresolved-comment
     audit and actor-sound audit"). Ten tests had required sounds that
     vanilla never sends to the acting player; three of them previously
     passed by enforcing SmolMC's non-vanilla echo (DEFECTS SND-01). New
     defects: ENT-08 (0-damage snowball). Book cloning now decodes
     `written_book_content`. The comparator, pressure-plate and snowball
     tests were rebuilt from source.
  7. Same-class audits, results: `levelEvent(player, 2001, ...)`, block-place
     sounds and bucket/bone-meal events are all asserted on observers or come
     from `except = null` calls; clean. Tick-tolerance scan: only the
     pressure-plate window was loose. `until` waits elsewhere are followed by
     exact assertions (e.g. item despawn 6000).
  8. (Superseded: JDK 25 now in `.tools/jdk25`, see REFERENCE.md.) Reference-server runs are blocked: 26.3 requires Java 25
     (`unz/version.json` `java_version: 25`). Cloud has 21 and the desktop VM
     has 11, with no network to fetch a JDK; the launcher runtime is a macOS
     binary. To unblock: put a Linux x64 JDK 25 under `.tools/` (cloud), or
     run the reference server on the Mac.
  9. The client socket now sets TCP_NODELAY on macOS as well. Rerun
     `world::` there and compare with `operator-gates-world-failures.tsv`.
  Prioritized queue:
  a. Reference-server differential runs (blocked, see 8). Most corrected redstone and
     container tests stop at MISSING, so their expectations are only
     source-traced. Running the same scenarios against the bundled 26.3
     server (offline mode) would validate expectations independently of
     SmolMC. First find the server jar (`/tmp/vl-reports/cp.txt` lists the
     classpath on the Mac).
  b. Same-class audits: LevelEvent 2001 and other `levelEvent(player, ...)`
     calls asserted on the breaking player; `BlockItem.place` sound on the
     placer; bucket sounds asserted on the user.
  c. Wide `is_none_or` / `unwrap_or` scan in assertions was clean apart from
     two registry-lookup fallbacks in APPROVED modules
     (`entities/ai_deep.rs:610`, `entities/projectiles.rs:244`). If the
     damage-type entry were missing, they would accept any type. Not edited:
     approved contracts need authorization.
  d. Remaining tick-exactness tolerances (`until` windows used as
     assertions); the pressure-plate case showed how loose ones hide
     defects.
  Ad-hoc cloud runs: export RUST_BACKTRACE=0, or logs grow about 6x.
- Next review targets are powered rail propagation, natural spawn controls
  and provenance, exact sleep quorum and death drop collection, output XP
  boundaries, and the missing stack component codecs. The source paths,
  false-pass risks, and corrected branches are in [VALIDATION.md](VALIDATION.md)
  and [SOURCE_COVERAGE.md](SOURCE_COVERAGE.md). The fishing snapshots only
  reached the ground-state gate so far. Run a stock-reference scenario to
  confirm capture timing before classifying rod wear.
- Check the remaining gate failures separately from the intended mechanics.
  The renamed crafting-menu case received its first snapshot and had no
  second stale-state response. The middle cell in the revised water case
  remained air after the first fixture source at the precondition. Locate
  each upstream cause before interpreting rename or source conversion.
- No stock-server replay adapter was added. The local Java reference probe
  verifies the dye, sound, and vehicle codec expectations. It is separate from
  SmolMC's wire-based behavioral suite and from independent source audits.
  Full behavioral coverage remains open. A larger test count alone does
  not settle the coverage inventory.

Use the shared optimized target. Local TCP bind may require explicit
loopback permission in the desktop executor.

```sh
export CARGO_TARGET_DIR=target/vanilla-likeness-opt
scripts/vanilla_likeness/test.sh vanilla_likeness:: -- --quiet > target/vl-recovered/logs/next-full.log 2>&1
python3 scripts/vanilla_likeness/index_failures.py target/vl-recovered/logs/next-full.log target/vl-recovered/logs/next-full-failures.tsv
scripts/vanilla_likeness/test.sh vanilla_likeness::protocol::handshake -- --test-threads=1
scripts/vanilla_likeness/test.sh vanilla_likeness::entities::fishing -- --test-threads=1
java -Xmx512m -cp "$(cat /tmp/vl-reports/cp.txt)" target/vl-recovered/reference-audit/Cycle3ReferenceAudit.java
```

## Antigravity continuation checkpoint, 2026-12-06

- Recovered the assignment, follow-ups and stop point from Antigravity
  an earlier automated continuation session. The local transcript
  and tool logs are under `~/.gemini/antigravity/brain/<conversation-id>/`
  in `.system_generated/logs/`. The follow-up at step 616 renews broad
  source coverage, independent review and isolated mutation testing. The
  last edit at step 1118 settled movement before starting the drowning
  interval measurement. The nine original `${VL_WORK_DIR:-/tmp/vl-work}/` area copies and
  the Codex mutation copy remain untouched. The Cycle 3 worker outputs
  recovered so far are present in the main working tree.
- Cycle 3 added 100 tests across crafting, world border and multiplayer,
  hoppers and dispensers, vehicles and villagers, enchantments and totems,
  and effects. Its full run is `target/vl-recovered/logs/agent3-cycle3-full.log`
  with `agent3-cycle3-full-failures.tsv`. It reports 5,702 tests, 1,841
  passed, 3,861 failed, zero ignored, and 152.44 s. This predates the final
  drowning fixture edit. Mutation evidence is in `agent3-mut3-*.log`.
- The final drowning edit passed one focused run and all eight repeats.
  See `antigravity-resume-drowning-allowed.log` and
  `antigravity-resume-drowning-repeat.log` in the same log directory. The
  desktop sandbox denied the loopback listener on a separate attempt.
  Rerun with local listener access. `CARGO_TARGET_DIR=target/vanilla-likeness-opt
  scripts/vanilla_likeness/test.sh vanilla_likeness::survival::air::drowning_repeats_every_20_ticks`
  uses the shared optimized target.
- Independent review of Cycle 3 sampled crafting, effects, vehicles,
  multiplayer, hoppers, dispensers, enchantments and totems. Corrected
  cases and remaining questions are recorded in [VALIDATION.md](VALIDATION.md).
  Keep the original failure index alongside the recovery runs.
- Added fishing launch, rod-hand retention, ground and midair wear, and
  sound tests. All three baseline hand and midair probes passed in
  `antigravity-resume-fishing.log`. The other two probes reached sound
  playback and the ground-state gate and failed. An additional launch
  probe was wired after that focused run.
- The isolated offhand mutation in `${VL_WORK_DIR:-/tmp/vl-work}/antigravity-fishing-mutation.scY1F5`
  dropped the `inventory.off()` check from `sim_tick_bobbers`. The offhand
  retention test failed while the no-rod control passed. The copy's
  production source was restored and compared with the live source.
  See `antigravity-fishing-mutation.log`. It reused a filesystem clone of
  the optimized target. No previous mutation copy was reused.
- Executed the installed 26.3 reference Java for red and blue dye blending
  and wire encoding, sound source and coordinate scaling, and the vehicle
  correction codec. See `antigravity-resume-reference-audit.log` and
  `target/vl-recovered/reference-audit/Cycle3ReferenceAudit.java`.

## Resume checkpoint, 2026-12-06

- Recovered the original assignment and prior execution history from the local
  Kiro session `sess_2f500716-61ea-4f86-b983-65aa17aa6bc4` under
  `~/.kiro/sessions/9fa0ffdd0bc4ac2e/`. The original prompt and seven
  follow-ups are in `messages.jsonl`; ten `sub-executions/*.jsonl` preserve
  area research and file-write history. No transcript or decompiled source
  was copied into the suite.
- Kiro saved the prior handoff under the session's
  `snapshots/3565775f/docs/vanilla-likeness/HANDOFF.md`. The live handoff
  includes subsequent work. `/tmp/vl-brief.md` and `/tmp/vl-recovered`
  are earlier briefing and recovery copies.
- Inspected all nine `/tmp/vl-work` workspaces and both repo recovery rounds,
  plus the older `/tmp/vl-recovered` copy and `/tmp/vl-brief.md`. Nothing in
  those locations was refreshed or deleted. The only unmerged area code was
  an exploratory entity logger with no assertions and obsolete block probes.
  The probes remain in the backups. First-round area source already landed.
- The checkout was ahead of the previous handoff. Compact chunk diagnostics,
  block-probe removal, and the fire test's no-regeneration fixture were
  already applied. `blocks/drops.rs` registers 605 cases. The older
  `/tmp/vl-drops.log` predates the change to mine to full vanilla progress
  and is not evidence for the current runner. Recheck the mining precondition
  separately from the loot outcome.
- The 4,622-test summary below is the last recovered full run. Its counts
  exclude the late-added drop tests. Detailed coverage and discrepancy
  accounting, source re-audit, and broader coverage remain active work.

## New execution and audits

| Run | Passed | Failed | Ignored | Time | Evidence |
| --- | ---: | ---: | ---: | ---: | --- |
| Inherited baseline | 1,009 | 3,613 | 0 | 432.53 s | `target/vl-recovered/logs/full2.log.gz` |
| First continuation run | 1,034 | 4,233 | 0 | 145.83 s | `target/vl-recovered/logs/resume-full.log` and index. Its mining and bow counts include the encoder error below. |
| Corrected 26.3 action wire | 1,132 | 4,137 | 0 | 145.84 s | `target/vl-recovered/logs/resume-wire-corrected.log` and `resume-wire-corrected-failures.tsv` |
| Movement, commands and fluids | 1,088 | 4,190 | 0 | 146.34 s | `target/vl-recovered/logs/resume-expanded.log` and index |
| TNT and initial chunk data tests | 1,132 | 4,151 | 0 | 152.56 s | `target/vl-recovered/logs/resume-light-explosions.log` and index. Its light-mask decoder was corrected afterward. |
| Full run after light decode correction and pose additions | 1,262 | 4,023 | 0 | 145.91 s | `target/vl-recovered/logs/resume-final.log` and `resume-final-failures.tsv` |
| Settle race fix + Agent 3 74-test expansion (`5,363` tests) | 1,780 | 3,583 | 0 | 166.38 s | `target/vl-recovered/logs/agent3-full.log` and `agent3-full-failures.tsv` (zero timeouts, zero deadlock guards, `harness_selftest` 14/14 passed) |
| Cycle 2 Wave A fixes + Wave B 239-test deep expansion (`5,602` tests) | 1,830 | 3,772 | 0 | 169.75 s | `target/vl-recovered/logs/agent3-cycle2-full.log` and `agent3-cycle2-full-failures.tsv` (`0` timeouts/deadlocks, `harness_selftest` 14/14 passed, 12/12 isolated mutations killed) |

- The shared encoder used obsolete `ServerboundPlayerActionPacket.Action`
  ordinals. Vanilla 26.3 inserted `CHANGE_DESTROY_DIRECTION` at 1, making
  ABORT 2, STOP 3, DROP_ALL 4, DROP 5, RELEASE 6, SWAP 7, STAB 8. This was
  documented locally by the original items author, who used a correct
  duplicate. Consolidated the independent encoder constants and added a
  wire regression test. The 26.3 correction restored all four bow cases
  and parts of the 605-case drop matrix. It does not change a production
  mechanic or any expected observation.
- A second log issue was in derived `Event::Debug`, which printed all raw
  bytes even after decoded chunk sections were compacted. Compact event
  debugging keeps `raw` intact, and its regression passes. Full log shrank
  from about 1 GiB to 8.8 MiB on these runs.
- Source re-audit isolated drowning health from natural regeneration and
  placed two independently summoned cows in the already loaded chunk for
  the identity test. Same-species cross-chunk pairing is a separate path.
- New coverage contains world keep-alive, movement, teleport, chunk credit,
  clock and multiplayer command cases. Added initial fields/health for six
  mob species, utility projectiles, bow and pearl timing, plus slab, torch,
  gravity, fluid and TNT cases and two furnace rejection tests. See
  [COVERAGE.md](COVERAGE.md) and [DEFECTS.md](DEFECTS.md).
- The generated IDs, recipe and block files reproduced byte-for-byte
  using the supplied archive and existing 26.3 reports. Command output in
  `target/vl-recovered/logs/generator-recheck.log`.
- Two mutation experiments used `${VL_WORK_DIR:-/tmp/vl-work}/resume-mutation.yIBCBZ` with
  its own build directory. A one-point cow health change failed the metadata
  test while the spawn-field control stayed green. Reversing top/bottom slab
  placement failed both adjacent side-boundary tests. Mutation artifacts and
  logs are under `target/vl-recovered/logs`, and both source edits were
  removed from the isolated copy.
- The focused 22-case world rerun after the light-mask decoder correction
  passed both tracked pose tests. Raw chunk counts were `(0, 0)` with three
  edited blocks in the palette, and the block-light mask was empty with a
  visible torch. Repeat through ordinary player placement to narrow the
  discrepancy. See `resume-world-final.log`.
- An executable reference audit checked action ordering, bow charge,
  one-second cooldown, torch emission, water delay, TNT fuse and BIT_SET
  bytes against the installed 26.3 jar. The small verifier is in
  `target/vl-recovered/reference-audit/ParityAudit.java`. Run it with
  `java -Xmx512m -cp "$(cat /tmp/vl-reports/cp.txt)" target/vl-recovered/reference-audit/ParityAudit.java`.
- `drop-run-variance.tsv` captures 72 drop outcomes that changed between
  two full runs with unchanged drop assertions. They failed at mining.
  Six isolated `bricks__diamond_pickaxe` runs reproduced that gate failure.
  Keep class ENV / INVESTIGATE until command delivery, tick phase and
  delayed commit are separated. See `drop-bricks-repeat.log`.
- The completed 5,285-case full run had no watchdog, timeout or deadlock
  guard failures. The failure index has 4,023 rows. It recorded 386 failing
  drop cases, versus 511 and 555 in the two earlier corrected-wire runs.
  Inspection has confirmed the variance is mostly before loot evaluation.
- Two follow-up world tests brought the snapshot to 5,287 parity tests.
  The focused world run finished with six passes and 18 failures.
  The negative chunk boundary passed. A player-placed torch reproduced the
  empty late-join block-light mask. Evidence is in `resume-world-placement.log`
  and `resume-world-placement-failures.tsv`.
- Two additional shared-chest cases bring the current snapshot to 5,289.
  Their targeted run reached the first player's menu, then the second
  open was rejected with `[System] The chest is in use.` Both failures are
  recorded in `resume-containers.log` and `resume-containers-failures.tsv`.
  Peer slot updates and contested pickup assertions were masked by this
  policy. No full rerun followed these targeted additions.

### Agent 3 completion update (2026-12-06): 5,363 tests (`+74`, all **Awaiting validation**)

1. **Fixed async block-commit mining race (`BLK-06`)**:
   - `submit_terrain` (`crates/sessions/src/worlds/lighting.rs`) runs lighting on
     `tokio::task::spawn_blocking` and clears `game.pending_commit` on
     completion. Previously `Server::settle()` only waited 6 ms of packet
     silence while `spawn_blocking` took ~15–18 ms, causing 72+ drop/mining
     precondition flakes.
   - Tracked player entity IDs on `Shared::player_entities` in
     `crates/sessions/src/vanilla_likeness/harness/mod.rs`, gated
     `Server::settle()` on `!self.has_pending_block_commit()`, and added
     `settle()` calls around `start`/`stop` in `blocks/mining_matrix.rs`.
   - Verified with `harness_settle_waits_for_async_block_commit`, 5/5 repeats
     of `bricks__diamond_pickaxe` (`agent3-bricks-repeat.log`), and two full
     `blocks::` runs (`agent3-blocks-run1.log` & `agent3-blocks-run2.log`):
     both finished at `1065 passed; 764 failed; 0 ignored` with zero TSV diff.
2. **Protocol 777 wire extensions (`harness/packets.rs`)**:
   - Audited against `unz/net/minecraft/network/protocol/game/*.java` and added
     26.3 codecs for `Cb::{ResetScore, SetActionBarText, SetDisplayObjective,
     SetObjective, SetScore, SetSubtitleText, SetTitleText, SetTitlesAnimation,
     ClearTitles, BossEvent}`, `out::{move_pos_flags, chat, player_abilities,
     creative_slot}`, verified by `harness_extended_26_3_codecs_match_wire_format`
     (`harness_selftest::`: 14/14 passed).
3. **Expanded coverage (`+74` tests across 6 subsystems; all Awaiting validation)**:
   - `world/` (`+37` -> 61 total: 30 passed, 31 failed): `generation.rs` (5),
     `persistence.rs` (6/6 passed), `weather.rs` (3), `movement.rs` (5),
     `commands.rs` (4), `protocol_edge.rs` (6), `multiplayer.rs` (+4),
     `feedback.rs` (4).
   - `survival::beds` (`+3` -> 270 total: 93 passed, 177 failed): daytime
     `no_sleep` overlay, nighttime `Pose.SLEEPING` + 100-tick skip, broken-bed
     `GameEvent(NO_RESPAWN_BLOCK_AVAILABLE=0, 0.0)`.
   - `entities/` (`+19` -> 40 total: 31 passed, 9 failed): `lifecycle.rs` (4),
     `ai.rs` (6/6 passed), `xp.rs` (3), `projectiles.rs` (+6).
   - `blocks/` (`+10` -> 1,839 total: 1,072 passed, 767 failed): `fluids.rs` (+5),
     `doors_farming.rs` (5).
   - `items::containers` (`+3` -> 285 total: 233 passed, 52 failed):
     `double_chest_opens_generic_9x6_with_90_slots`,
     `contested_ground_item_pickup_has_exactly_one_winner` (PASSED),
     `two_players_viewing_same_furnace_see_shared_smelting_progress`.
4. **Independent mutation validation (isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/mutation-agent3`, removed after run)**:
   - `agent3-mutation-mining.log` (`gameplay.rs:146` `30. -> 20.`):
     `stone__diamond_pickaxe::stop_after_n_minus_1_ticks_rejected` FAILED, control
     `torch__hand::start_destroys_instantly` PASSED (`30. -> 25.` kept 3*p=0.64 < 0.70, hence cross-boundary divisor `20.` used).
   - `agent3-mutation-persistence.log` (`world_save.rs:322` `&edits -> &[]`):
     `placed_and_broken_blocks_persist_across_restart` FAILED, control
     `world_day_time_persists_across_restart` PASSED.
   - `agent3-mutation-bow.log` (`replication/combat.rs:3492` linear bow curve):
     `bow_draw_ten_ticks_has_nonlinear_power` FAILED, control
     `entities::pairing::cow::add_entity_fields` PASSED.
   - `agent3-mutation-movement.log` (`lib.rs:2421` bypass `collision::resolve`):
     `survival_player_moving_into_solid_wall_is_corrected_by_teleport` FAILED,
     control `relative_position_step_replicates_delta_to_observer` PASSED.
5. **Full suite execution (`target/vl-recovered/logs/agent3-full.log`)**:
   - `1780 passed; 3583 failed; 0 ignored; 0 measured; 126 filtered out; finished in 166.38s`.
   - Zero `HARNESS TIMEOUT`, zero `HARNESS DEADLOCK GUARD`, 14/14 `harness_selftest`.
   - Per-area failures (`agent3-full-failures.tsv`): `blocks` 767, `crafting` 2400,
     `survival` 177, `combat` 130, `items` 52, `world` 31, `protocol` 17, `entities` 9.

### Agent 3 Cycle 2 completion update (2026-12-06): 5,602 tests (`+239` Wave B) & Wave A/B/C validation

1. **Wave A & Wave B independent audits ([VALIDATION.md](VALIDATION.md))**:
   - Audited all existing suites with 5 parallel read-only `research` sub-agents (Wave A) and audited all 15 new Wave B modules/3 generators with 2 more independent `research` sub-agents + a full `unz/` source survey ([SOURCE_COVERAGE.md](SOURCE_COVERAGE.md)).
   - Fixed all validator-caught test bugs (`protocol/join.rs`, `world/{chunks,movement,commands,protocol_edge}.rs`, `survival/{air,food}.rs`, `items/{hands,containers,durability_components}.rs`, `blocks/{placement_matrix,fire_neighbors}.rs`, `entities/{lifecycle,ai,attributes_matrix,projectiles_deep}.rs`), plus retry-on-`Busy` in `harness/mod.rs::fixture_block` and 150ms real-time Configuration `KeepAlive` timeout in `protocol/state_transitions.rs`.
   - Reconciled isolated vs full `blocks::` run difference (`agent3-blocks-run2-failures.tsv` `764` vs `agent3-full-failures.tsv` `767`): difference was strictly the 3 newly authored failing tests (`doors_farming::bonemeal_on_wheat_...` + 2 `fluids::*`), confirming zero residual nondeterminism.
2. **Wave B generators & deep modules (`+239` tests)**:
   - `blocks`: `scripts/vanilla_likeness/placement_derive.py` -> `blocks/placement_generated.rs` (`61` pillars, `101` slabs, `97` stairs, `22` trapdoors, `15` directional), `blocks/placement_matrix.rs` (`54`: `10/54`), `blocks/redstone.rs` (`16`: `0/16`), `blocks/fire_neighbors.rs` (`12`: `3/12`).
   - `entities`: `scripts/vanilla_likeness/entities_derive.py` -> `entities/generated_mobs.rs` (`90` summonable mobs), `entities/attributes_matrix.rs` (`27`: `10/27`), `entities/ai_deep.rs` (`11`: `4/11`), `entities/projectiles_deep.rs` (`11`: `0/11`).
   - `world` + `protocol`: `world/movement_deep.rs` (`16`: `0/16`), `world/lighting_deep.rs` (`10`: `0/10`), `world/gamerules_modes.rs` (`16`: `2/16`), `world/commands_deep.rs` (`15`: `0/15`), `world/persistence_deep.rs` (`10`: `7/10`), `protocol/state_transitions.rs` (`11`: `5/11`).
   - `combat` + `items`: `scripts/vanilla_likeness/damage_derive.py` -> `combat/generated_damage_types.rs` (`51` damage types, `36` tags), `combat/damage_matrix.rs` (`17`: `8/17`), `items/durability_components.rs` (`13`: `4/13`).
3. **Wave C expanded isolated adversarial mutations (`8` new + `4` Cycle 1 = `12/12` killed cleanly)**:
   - Batch 1 (`${VL_WORK_DIR:-/tmp/vl-work}/mut-batch1`, removed): `agent3-mut2-fall.log`, `agent3-mut2-exhaustion.log`, `agent3-mut2-reach.log`, `agent3-mut2-take_item.log` — all 4 killed targets while controls stayed green.
   - Batch 2 (`${VL_WORK_DIR:-/tmp/vl-work}/mut-batch2`, removed): `agent3-mut2-chest_event.log`, `agent3-mut2-mob_death_event.log`, `agent3-mut2-equipment.log`, `agent3-mut2-inventory.log` — all 4 killed targets while controls stayed green.
4. **Cycle 2 full suite (`target/vl-recovered/logs/agent3-cycle2-full.log`, `169.75s`)**:
   - `1,830 passed; 3,772 failed; 0 ignored; 126 filtered out` (`blocks` 1085/1921, `combat` 191/330, `crafting` 110/2510, `entities` 45/89, `items` 236/298, `protocol` 16/40, `survival` 92/270, `world` 39/128, `harness_selftest` 14/14, `harness` 1/1, `vanilla` 1/1). Zero timeouts, zero deadlock guards, zero non-owned file edits.
   - Continuing immediately into Cycle 3 (`crafting/{book,menus,semantics,wire}.rs`, `world/{world_border,multiplayer_races}.rs`, `blocks/hoppers_dispensers.rs`, `entities/vehicles_villagers.rs`, `combat/enchantments_totem.rs`, `survival/effects_matrix.rs`).

```sh
scripts/vanilla_likeness/test.sh vanilla_likeness:: -q > target/vl-recovered/logs/full.log 2>&1
python3 scripts/vanilla_likeness/index_failures.py target/vl-recovered/logs/full.log target/vl-recovered/logs/failures.tsv
```

Cargo exits 101 when parity assertions fail. Check the libtest summary and
the index for a normal run. Keep inherited logs and snapshots. The source
backlog includes lighting, weather, persistence, world generation, pathfinding,
mob breeding/lifecycle, contested shared state, container recipes and a
systematic independent approval pass. Existing count is not a completion goal.

## Next source entry points

| Gap | Source starting points | Unfinished validation |
| --- | --- | --- |
| Persistence and generation | `world/level/storage/{LevelStorageSource,PlayerDataStorage}.java`, `world/level/chunk/storage/SerializableChunkData.java`, `world/level/levelgen/{FlatLevelSource,flat/FlatLevelGeneratorSettings}.java` | Match a vanilla preset before comparing columns. Start from an isolated saved fixture, save and restart, then verify observations over the normal entry points. |
| Weather and environmental travel | `server/level/ServerLevel.java` `advanceWeatherCycle`, `world/entity/LivingEntity.java` `travelInWater` / `travelInLava`, `EntityFluidInteraction` | Add deterministic weather setup and separate server-simulated entity travel from client-authoritative player movement. |
| Mob behavior and XP | `world/entity/ai/{goal/{RangedBowAttackGoal,SwellGoal},navigation/GroundPathNavigation}.java`, `world/entity/ExperienceOrb.java`, `world/entity/player/Player.java` `giveExperiencePoints` | Trace collision, goal transitions, invulnerability and orb pickup into XP. Control daylight and AI setup state. |
| Cross-client shared state | `AbstractContainerMenu.broadcastChanges`, `ItemEntity.playerTouch`, `ChunkMap` pairing/unpairing | Exercise concurrent mutations, item ownership and observer order with two clients. |

## The assignment (abridged; the user's original prompt is authoritative)

Build an exhaustive vanilla 26.3 behavioural parity suite named
`vanilla-likeness`. Expected values come only from the decompiled vanilla
source in `unz/` (plus vanilla data generator reports from the same build).
The suite must have hundreds to thousands of meaningful, sourced,
independent tests across all gameplay subsystems. Each test documents its
source, path, rationale, detected defects and limits. Never weaken tests to
match SmolMC. Never fix SmolMC. Never disturb other agents' uncommitted work
(the working tree has many changes that are not ours). Every test must have
bounded execution. Maintain a coverage inventory and a defect inventory.
Mark everything as awaiting independent validation. Keep going until the
coverage criteria are met; do not stop at milestones.

## Files we own (everything else in the tree belongs to other agents)

- `crates/sessions/src/vanilla_likeness/**` (the suite)
- `crates/sessions/src/worlds.rs`: ONE user-authorized `#[cfg(test)]`
  read-only hook, `test_light_pending` (beside `test_game`). The rest of that
  file belongs to other agents.
- `scripts/vanilla_likeness/{reference_import.sh,reference_server.py,offline_*.sh,standin/}`
  and `.tools/jdk25/` (git-ignored); see REFERENCE.md.
- `crates/sessions/src/lib.rs`: ONE inserted block only:
  `#[cfg(all(test, unix, feature = "vanilla-likeness"))] mod vanilla_likeness;`
- `crates/sessions/Cargo.toml`: `[features] vanilla-likeness = ["tokio/test-util"]`
- `scripts/vanilla_likeness/*` (run_datagen.sh, derive.py, isolated_copy.sh,
  test.sh, crafting_derive.py, blocks_derive.py, index_failures.py)
- `docs/vanilla-likeness/*` (README, AUTHORING, AGENT_BRIEF, HANDOFF, areas/)
- Nothing is committed. Do not stage or commit other agents' files.

## How to run

```sh
scripts/vanilla_likeness/test.sh vanilla_likeness::            # full suite, ~7.5 min
scripts/vanilla_likeness/test.sh vanilla_likeness::combat:: -q  # one area
```
Runner = own target dir `target/vanilla-likeness-opt`, world/chunks crates
at opt-level 2 via `--config` (Cargo.toml untouched). Redirect the full run
to a file and use `index_failures.py` for first-failure indexing.

## Historical Kiro baseline (2026-12-06, 7m16s)

`test result: FAILED. 1009 passed; 3613 failed` over 4622 tests.
Compact failure index: `target/vl-recovered/logs/full2-failures.tsv`
(test, panic location, first message line). Full log:
`target/vl-recovered/logs/full2.log.gz`.

| Area | Tests | Failing | Area doc | State |
| --- | --- | --- | --- | --- |
| protocol (join) | 29 | 17 | none yet (doc comments in `protocol/join.rs`) | done for join sequence |
| harness self-tests | 11 | 0 | README | done |
| combat | 313 | 130 | `areas/combat.md` (complete, 28 defects CMB-01..28) | complete first pass |
| survival | 267 | 175 | MISSING | tests recovered; needs audit + doc + extension |
| items | 280 | 49 | MISSING | tests recovered; needs audit + doc + extension |
| crafting | ~2508 | 2399 | MISSING | generated recipes/smelting/fuel recovered; semantics.rs & wire.rs empty; needs audit + doc |
| blocks | ~1213 | 843 | MISSING | generated mining matrix recovered; placement/updates/fluids/TNT not written; needs audit + doc |
| world | 0 | - | - | NOT STARTED (scope in AGENT_BRIEF-style prompt below) |
| entities | 0 | - | - | NOT STARTED |

Failure breakdown (full2): crafting 1211 MISSING fixture (unsupported
items), 1033 result-slot-empty (unsupported recipes), 126 fuel tests
"litTotalTime reported not reached within 10 ticks" (UNTRIAGED: check whether
the 10-tick bound is justified by vanilla), 29 smelting asserts. blocks 440
MISSING fixture, 383 mining-matrix asserts, 20 `until`. Survival, items,
combat and protocol failures are assertion failures in their own modules.

## Recovered work and backups

- `target/vl-recovered/round1/<area>/`: the first sub-agent run (combat,
  survival, items, crafting, blocks), already integrated into main.
- `target/vl-recovered/round2/`: second (cancelled) run. Only trivial
  output: blocks removed its scratch `probe.rs` (not yet applied in main),
  entities created only a 1-test probe stub (not integrated), and loose
  analysis files (`baseline_cat.json`, `derive_report.json`,
  `gen_check.rs`, `si-*.log`, `*.log.gz`).
- `${VL_WORK_DIR:-/tmp/vl-work}/<name>/` are isolated working copies. `isolated_copy.sh`
  REFRESHES them with `rsync --delete`. Back up any area work in them before
  re-running it.

## Fixed so far (do not regress)

1. Terrain cache: `harness::cached_base` shares the immutable generated base
   across tests. Self-tests prove byte-identical encoding and edit isolation.
2. Deadlock: `ctx` closures in `crafting/{recipes,smelting}.rs` held
   `k.c.st()` inside `format!` while `k.events(m)` re-locked. Fixed by
   reading into locals. Harness now uses `lock_now` (try_lock: panics with
   `HARNESS DEADLOCK GUARD` instead of hanging).
3. Bounded execution: `settle` 30 s real-time cap; login/configuration reads
   30 s (`real_deadline`); per-test watchdog 600 s (`VL_TEST_TIMEOUT_SECS`)
   aborts with the test name; `until` is tick-bounded.
4. Poisoned production mutex: `fixture_inventory` resolves items before
   locking game state; `with_game` runs under catch_unwind. This removed
   1211 production-code panics in `inventory.rs` AccountLease::drop.

## Inherited issues and next steps

Items 1, 2, 5 and 7 below describe the earlier handoff. Output diagnostics
and scratch-probe cleanup are complete. World/entity coverage and the
inventories now exist and need further expansion.

1. **Huge failure output (INFRA).** `Cb::Chunk { sections }` derives Debug,
   so `fmt_events` and `until` diagnostics print whole chunk sections, about
   1 MB per failure. Fix in the harness: give chunk sections a summarising
   Debug (newtype or manual impl), and keep `ClientState.chunks` usable.
   First grep for direct `sections` uses in the areas. This does not weaken
   any assertion.
2. Apply the round-2 blocks change (delete `blocks/probe.rs` + its `mod` line)
   after confirming it is a scratch probe. Resolve the unused
   `for_each_drop_case` macro warning in `blocks/generated.rs` (wire up drop
   tests or delete it).
3. Write missing area docs (`areas/{survival,items,crafting,blocks}.md`) per
   `areas/TEMPLATE.md`, using `full2-failures.tsv` to classify failures.
   Audit those areas' expectations against `unz/` first. They were authored
   by agents whose final reports were lost.
4. Triage the 126 fuel `until` failures (vanilla lights in the
   furnace's serverTick right after fuel insertion; check the bound).
5. Write new areas `world` and `entities` (scopes below).
6. Extend survival/items/crafting/blocks coverage per the gaps listed in
   the prompts below.
7. Build `docs/vanilla-likeness/COVERAGE.md` and `DEFECTS.md` by
   aggregating the area docs, and add the protocol/join defects (17 failures:
   dimension key `smolmc:bootstrap`, missing ChangeDifficulty / SetHeldSlot /
   permission EntityEvent / RecipeBookSettings / InitializeBorder /
   ServerData / TickingState / PostEffects, initial stateId 0 not 1, starter
   kit, PlayerInfo action mask 0x8f, no join message to others).
8. Mutation validation for areas other than combat (in isolated copies only).

## Parallel authoring recipe

Sub-agents get `docs/vanilla-likeness/AGENT_BRIEF.md` (rules + isolation
workflow) as a context file and one area each. They work in
`${VL_WORK_DIR:-/tmp/vl-work}/<area>`, then rsync back ONLY their area dir, doc and scripts.
The suite owner then adds `mod <area>;` to `vanilla_likeness/mod.rs`
(alphabetical), builds, runs, and updates this file.

Area scopes not yet done (paste into the sub-agent prompt with the brief):
- **world**: keep-alive (15000 ms = 300 ticks), timeout reason, teleport
  confirm/resend after 20 ticks, invalid/too-fast/wrong movement, client-loaded
  gating, chat limits/illegal chars/spam, quit broadcast, duplicate login;
  chunk batching/MAX_UNACKNOWLEDGED_BATCHES/center/forget/order/contents;
  entity tracking (spawn contents, ordering, move deltas vs position sync,
  head rotation, shared flags/pose, ServerboundPunch, equipment, untrack);
  time & SetTime cadence; command tree and op-only rejection for non-ops,
  /list; respawn/game-mode packets (not duplicating combat/death.rs).
- **entities**: per-mob spawn type/metadata (walk defineId through class
  hierarchy)/attributes; idle physics; death events 3/60 and removal at 20;
  loot ranges; XP; zombie/creeper/skeleton behaviour; projectiles (bow power
  curve, arrow physics/damage/crit, snowball/egg, ender pearl + cooldown,
  bobber); XP orbs and SetExperience formulas; entity ID lifecycle.

## Conventions an auditor will check

- Doc block: VANILLA / PATH / EXPECT / WHY / DETECTS / LIMITS (AUTHORING.md).
- Failure classes: DISCREPANCY, MISSING, POLICY, INFRA, ENV, CONCURRENT,
  INVESTIGATE.
- Traps already found (reuse them): world border warningTime is 300
  (Settings.DEFAULT), not 15; the initial container stateId is 1; the joiner
  does not receive its own join message. combat.md lists more (the window
  uses damageCooldownTime, 26.3 has no serverbound swing, getY(0.5) float
  rounding, and others).

## Post-campaign fix phase — combat respawn regression + survival residuals, 2026-12-24

User-directed follow-up to the closed campaign: fix the combat regression
and satisfy the remaining Survival reds. Both landed with full gates and a
fresh `survival-fixes-2026-12-24` snapshot (`a74a87f`).

- **Combat 100.0% (2,670/2,670)** — `7c0279b`. The s119 JOIN parity
  (`627eb47`) made Login carry the real level key, but the same-dimension
  world-spawn fallback respawn still hardcoded `smolmc:bootstrap`
  (`respawn_with_previous`) → 5 registered reds since ci-restoration. Fix:
  unified Respawn packet construction on `dimension_key(respawn_plan.dim_id)`
  (`PlayerList.respawn` → `createCommonSpawnInfo(player.level())`; mask 0 on
  death respawn; cross-level keep-3 site untouched). Amendment:
  `death::respawn_packet_fields` stale bootstrap expectation replaced
  (vanilla-derived `minecraft:overworld`; unz proof + area record +
  capture-from-post-fix-stream provenance). Gates: families 22/22, death::
  19/19 ×2, stock differential 105/105 (`shard-hnnjuy0g`), full `combat::`
  2,669P/1F (sole red = `damage_matrix::on_fire_bypasses_armor…` intermittent
  flake — expectation NOT amended), mutations 2/2 KILLED.
- **Survival 99.5% (397/399)** — `86cc265` (SUR-17 + SUR-16). Four
  production fixes: starvation bypasses Resistance (`bypass_effects` from
  `TAG_BYPASSES_EFFECTS`; starve-only tag), join-empty fists (factory swords
  cleared for new non-ArenaKit accounts; POLICY supersession recorded —
  JOIN-04 kit-clear stays open), absorption removal same tick window
  (deadline = damage instant), levitation fly-kick exemption (movecheck
  `Context.levitation` guard; both the survival and world rows flip green).
  Amendment: `haste_0_attribute_modifier` / `mining_fatigue_2_attribute_modifier`
  re-derived effect-only under join-empty (capture-before-write provenance;
  detection strengthened). Fresh validator ACCEPT; mutations 4/4 KILLED.
  The 2 remaining reds are recorded L4 harness flakes (air refill ingress,
  food-cap exhaustion). Air: a coordinator biased-select packet-first
  experiment was REVERTED (failure signature unchanged; not amended into
  any claim).
- **Snapshot** `survival-fixes-2026-12-24` (`a74a87f`): 7,372/13,423
  (54.9%); protocol 53 reds = 52 registered + one PRE-EXISTING intermittent
  `saved_position::latest_position_before_restart_is_the_restored_one_smolmc`
  watcher race — verified failing 5/6 on baseline bytes `7975476` (detached
  worktree run), i.e. NOT attributable to the fix commits; recorded, not
  amended. World 67.1% (join-empty bonus closures: give-command overflow,
  creative slot set).
