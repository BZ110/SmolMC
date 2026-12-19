# Entities — edge tax-land polar bear / panda / parrot trio

Module: `crates/sessions/src/vanilla_likeness/entities/`
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_tax_land_`
Status of every test: **awaiting independent validation**.

Lane: ENTITIES EXPAND — POLAR BEAR / PANDA / PARROT trio.
Uniform setup mask: `ENT-edge_polarbear_panda_parrot-01`. Stock-only witnesses:
the trio is absent from SmolMC's `/summon` MobKind roster — 21 kinds at base
`eb14292` (`replication/mobs.rs:44-99`), 26 kinds on current main
(grep-verified 2026-12-19: `mobs.rs:44-119`; +5 since base —
Chicken/ElderGuardian/Evoker/Witch/WitherBoss; trio absent at both);
`commands/handlers.rs:1199-1201` answers
`commands.summon.failed` for unknown kinds; the control API refuses too —
`lib.rs:1488-1490` `spawn_mob_inner` InvalidRequest). Every non-stock backend
dual therefore panics with the mask wording; that is the EXPECTED negative
result, not a defect. The vanilla contract asserted below is stock-witnessed
against real vanilla 26.3 only — never labelled a SmolMC defect.

Files (copy `/tmp/vl-work/ent-pbp`, base `eb14292dfc03dcab31a082b79666abc675b25f16`):

1. `entities/edge_tax_land_polarbear_support.rs` — mask, re-derived wire
   indices, timing constants, readers (`bool_rows`/`last_bool`,
   `scene_sounds` = sound_reports scene isolation, `last_player_health`),
   `require_pbp_surface`, self-check test.
2. `entities/edge_tax_land_polarbear_combat.rs` — PB1/PB2/PB3/PB5a/PB5b.
3. `entities/edge_tax_land_panda_genes.rs` — PD1..PD5.
4. `entities/edge_tax_land_polarbear_loot.rs` — PB4/PD6/PR5 +
   `give_plain_sword`, `OP_LOOT = "SpawnOp"`, post-equip window `mk`.
5. `entities/edge_tax_land_parrot_fall.rs` — PR1/PR2/PR3.
6. `entities/mod.rs` — copy-only registration (5 mod lines after the
   armadillo block; reconcile insert region at integration — main moved).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...` / `unz/data/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| PB1 attack cadence + damage + standing telegraph + warning cooldown | `PolarBear.java:111` (6.0 dmg), `MeleeAttackGoal.java:146-148` via `Goal.java:48-54` (`adjustedTickDelay(20)` unscaled), `PolarBear.java:294-318` (telegraph) | `stock_polarbear_attack_cadence_and_standing_telegraph` | hits ≥2, gap ∈ [16,24] (20t law + jitter band), health deltas EXACTLY 6.0 (20→14→8), telegraph window ≥1 sample, warning cooldown 40t; difficulty NORMAL set first (EASY trap) |
| PB2 baby no-retaliation vs adult control | baby targeting gate (`PolarBear` target selection; `HurtByTargetGoal` alert-others law EXCLUDED — E4) | `stock_polarbear_baby_no_retaliation_adult_control` | baby hit → NO retaliation (target stays clear); adult control retaliates; NoAI/BABY probe pair (idx 15/16, Bool readers — D7) |
| PB3 baby-gated player targeting | same targeting gate, player-approach leg | `stock_polarbear_baby_gated_player_targeting` | baby ignores approaching player; adult engages |
| PB5a anger re-aggro within band | anger end time = `UniformInt.of(400,780)` inclusive (`TimeUtil.rangeOfSeconds(20,39)`), NOT synched — behavior-only (D3) | `stock_polarbear_anger_reaggro_within_band` | re-aggro at T+300 guaranteed inside band |
| PB5b anger expiry past band | same | `stock_polarbear_anger_expires_after_band` | no-aggro at T+900 past band; disjunctive bracket with PB5a |
| PD1 gene pairing + attribute deviation | `Panda.java:81-82` (EAT_COUNTER declared before MAIN_GENE — index chain, D1), health attribute 20.0 | `stock_panda_gene_pairing_and_health_deviation` | MAIN/HIDDEN gene NBT `{MainGene:"weak",HiddenGene:"weak"}` → wire idx 21/22; health Float(20.0) at idx 9 |
| PD2 worried + thunder sit | `isThundering()` = `getThunderLevel(1.0) > 0.9` = product of both levels (`Level.java:746-748`); BOTH ramp +0.01/tick (`ServerLevel.advanceWeatherCycle :786-800`) → product crosses 0.9 at ~95t (quadratic, D11) | `stock_panda_worried_thunder_sits` | sit bit FLAGS 23 bit 3 cannot appear before ~95t after `/weather thunder` from clear; window 130t; clear ramp-down crosses ~6t (window 10 kept) |
| PD3 unhappy cascade + cant_breed | `Animal.setInLove` broadcasts EntityEvent 18 (`Animal.java:182-189`, D2); `BreedGoal.canUse` requires free in-love partner (`BreedGoal.java:35-42`, D13a); counter law T+3/T+18 | `stock_panda_unhappy_cascade_no_bamboo` | UNHAPPY ramp 31..0 over T..T+31 (idx 18); CANT_BREED MULTISET {t0a+3, t0b+3, t0a+18, t0b+18} (two emitters × counter-29/14 law); no-baby precondition; SIMULTANEOUS feeds |
| PD4 baby sneeze cascade | weak-gene roll 1/`reducedTickDelay(500)` per eligible tick (`Panda.java:988`; `Goal.reducedTickDelay = ceil(t/2)`), RE-TRIGGERS (D12b) | `stock_panda_baby_sneeze_cascade` | first sequence window [S,S+20]: PRE at S, SNEEZE at S+20 exact; later sequences ≥21t spacing (F1: no cooldown — canUse re-rolls at S+21; count is RNG); bounded retry ≤6000t, P(miss) ~3.6e-11 (D5/F2) |
| PD5 playful cliff-edge roll | `PandaRollGoal.canUse` first branch RNG-free, fires first eligible tick (`Panda.java:1061-1071`, D13b); yaw via summon `Rotation:[0.0f,0.0f]` (D6) | `stock_panda_playful_roll_cliff_edge` | flag-4 R..R+32 + impulse band; mark BEFORE the 5-tick onGround settle |
| PB4 bear raw-fish drop law | `unz/data/minecraft/loot_table/entities/polar_bear.json`: cod w3 / salmon w1 one pool roll; `furnace_smelt` CONDITIONAL (`#minecraft:smelts_loot` is an ENCHANT condition) ⇒ bare-sword kill drops RAW; `set_count` uniform 0..2 REPLACES count; looting 0..1 at level 0 ⇒ +0 (D4) | `stock_polarbear_raw_fish_drop_law` | outcome space: zero items OR exactly ONE ItemEntity of cod\|salmon count 1..2; NoAI leg doubles as MOB_FLAGS 15 probe; XP leg EXCLUDED (R1 mechanism note) |
| PD6 panda bamboo drop law | `panda.json`: ONE unconditional bamboo entry, `set_count` fixed 1 | `stock_panda_bamboo_drop_law` | EXACTLY one ItemEntity, bamboo ×1 exact |
| PR5 parrot feather drop law | `parrot.json`: feather uniform 1..2 | `stock_parrot_feather_drop_law` | EXACTLY one ItemEntity, feather count 1..2 |
| PR1 variant pairing + CLAMP | `Parrot.VARIANT` idx 20 (declaration order, D1); NBT clamp to enum range | `stock_parrot_variant_pairing_and_clamp` | `{Variant:2}` → idx 20; CLAMP: 99→4, -1→0 = omitted |
| PR2 tame/sit/owner pairing | `TamableAnimal` FLAGS 18 / OWNER 19 (D1) | `stock_parrot_tame_sit_owner_pairing` | `{Owner:[I;w,x,y,z],Sitting:true}` → idx 18/19 + owner UUID meta |
| PR3 no fall damage (empty NBT) | fall-damage check is AI-independent; NoAI mobs have NO gravity (`LivingEntity.aiStep` gates `travel` with `isEffectiveAi`, `LivingEntity.java:3317`; `Mob.isEffectiveAi = !isNoAi()`, `Mob.java:1419`, D14) | `stock_parrot_no_fall_damage` | drop from height → zero fall damage; glide damping EXCLUDED (scope note) |
| self-check | — | `edge_tax_land_polarbear_support_self_check` | mask constant, index constants, reader contracts (runs on any backend, GREEN) |

Duals: every `stock_*` witness above has a same-named non-`stock_` dual that
panics with `SETUP MASK (ENT-edge_polarbear_panda_parrot-01)` on non-stock
backends (16 duals). Fixtures only establish preconditions; each witness
proves the action happened (event windows, exact asserts), bounded virtual
ticks, fresh observations.

## Defects

None found and none reportable: SmolMC has no trio surface at all (mask red
is the expected negative result, above). No production code was touched.

## D-ledger (derivation corrections / resolutions)

D1. INDEX-CHAIN: memo's LivingEntity "health 13" followed defineSynchedData
    order — WRONG for wire. Declaration order (ClassTreeIdRegistry +
    SynchedEntityData.Builder.define at accessor.id()) gives HEALTH=9.
    Corrected chain: PolarBear STANDING=18; Panda UNHAPPY 18/SNEEZE 19/
    EAT 20/MAIN 21/HIDDEN 22/FLAGS 23 (memo's EAT 23/MAIN 20/HIDDEN 21/
    FLAGS 22 WRONG — EAT_COUNTER declared `Panda.java:81` before
    MAIN_GENE `:82`); TamableAnimal FLAGS 18/OWNER 19; Parrot VARIANT 20.
    Entity 0-7; LivingEntity HEALTH 9; Mob 15; AgeableMob BABY 16.
D2. PD3 CONDITIONAL RESOLVED: `AgeableMob.setInLove` wire-observable —
    `Animal.setInLove` broadcasts EntityEvent 18 (`Animal.java:182-189`);
    PD3 ships WITH the EntityEvent-18 precondition proof.
D3. PB5 DESIGN: disjunctive two-phase (PB5a re-aggro at +300 guaranteed
    inside 400..780 band; PB5b no-aggro at +900 past band) — anger end
    time is NOT synched; behavior-only per coordinator ruling. Band =
    `UniformInt.of(400,780)` inclusive (`TimeUtil.rangeOfSeconds(20,39)`).
D4. LOOT TABLE OUTCOMES (`unz/data/minecraft/loot_table/entities/`):
    polar_bear.json — cod weight 3 / salmon weight 1 (one pool roll picks
    exactly one entry), furnace_smelt is CONDITIONAL (is_on_fire OR
    direct_attacker smelts_loot enchant) ⇒ UNARMED kill drops RAW fish;
    set_count uniform 0..2 REPLACES the entry count;
    enchanted_count_increase looting 0..1 (level 0 ⇒ +0). Outcome: zero
    items OR exactly ONE ItemEntity of cod|salmon with count 1..2.
    panda.json — bamboo ×1 (set_count fixed 1). parrot.json — feather
    uniform 1..2.
D5. PD4 bound justified: weak-gene sneeze roll 1/250 per eligible tick
    (`Panda.java:988` nextInt(reducedTickDelay(500));
    `Goal.reducedTickDelay = ceil(t/2)`); bounded retry ≤6000 ticks,
    P(miss) ~3.6e-11 (F2: the original ≈2.7e-7 figure was an arithmetic
    error; the 6000-tick bound itself stays conservative/sound).
D6. PD5 determinism: cliff-edge first branch (block below step-offset is
    air) is RNG-free; yaw via summon NBT `Rotation:[0.0f,0.0f]`.
D7. PROBE P-A RED→FIX: boolean accessors (idx 16 BABY, idx 18 PolarBear
    STANDING) pair `MetaValue::Bool`, NOT Byte — byte_rows missed them
    (vacuous negatives + predicate failure). Added bool_rows/last_bool;
    switched all PB_STANDING/AGE_BABY sites. Re-probe GREEN
    (probe-jdldzbkq). Probe also confirmed polar bear idx 9 = Float(30.0)
    at spawn and idx 15 = Byte(1).
D8. PROBE P-E RED→FIX (race): `set_difficulty`'s stock chat reply
    (chat.type.admin) arrives ASYNC and raced into the next summon's reply
    window (summon DID succeed — commands.summon.success present — but the
    helper takes texts.first()). Fix: `steps(b,2)` settle after every
    set_difficulty (5 sites in the combat file).
D9. PROBE P-E RED×3→FIX (stacked harness truths): (a) Bool pairing (D7);
    (b) set_difficulty reply race (D8); (c) same-tick punch after summon
    leaves the bear targetless → `b.tick(2)` settle before out::attack
    (the edge_ai_animals.rs:58-61 passing pattern); (d) player regen drift:
    `FoodData.java:50` heals saturation/6 per 10 ticks once hurt at food ≥20
    (observed 20 → 14.833333 = 6.0 hit + 5/6 heal) → gamerule
    `natural_health_regeneration false` added to all 5 combat tests
    (isolates the 6.0 damage law).
D10. PROBE P-E RED→FIX (sound transport): stock ENTITY sounds arrive as
    POSITION-BASED `Cb::Sound` ONLY — `ServerLevel.playSeededSound`
    (`ServerLevel.java:1117-1128`) broadcasts ClientboundSoundPacket (pos =
    floor(pos·8) wire ints, `ClientboundSoundPacket.java:14,27-28`); ZERO
    Cb::SoundEntity packets observed. The SoundEntity.id reader
    (entity_sounds) is INVALID → replaced with `scene_sounds` =
    sound_reports (scene-isolation window match, the equine/warden
    pattern).
D11. PROBE P-F RED→FIX (weather ramp law): `isThundering()` =
    `getThunderLevel(1.0) > 0.9` = `thunderLevel × rainLevel > 0.9`
    (`Level.java:746-748`); BOTH levels ramp +0.01/tick from clear
    (`ServerLevel.advanceWeatherCycle :786-800`) → the PRODUCT crosses 0.9
    at ~95 ticks (quadratic ramp). PD2 thunder window 10 → 130 ticks; the
    clear ramp-DOWN crosses at ~6 ticks (window 10 kept). Law text: the
    panda sits only once isThundering — the sit bit CANNOT appear before
    ~95 ticks after `/weather thunder` from a clear baseline.
D12. SHARD 4mbc74iz RED×3→FIX: (a) PD3: stagger loop marked AFTER `poke` —
    `poke`'s trailing `quiet()` DRAINED the EntityEvent 18 broadcast
    (`Animal.java:188`) before the window opened. Fix: mark BEFORE poke
    (established breed-lane ordering, edge_breed_breeding.rs:103-105). The
    2.0 FREEZE (source_type 22 = registry index 22, DamageTypes.java
    register order) damage on both pandas in the window is environment
    noise — not asserted, harmless (20→18 HP). (b) PD4: weak-baby sneeze
    RE-TRIGGERS — `PandaSneezeGoal` re-rolls 1/reducedTickDelay(500) per
    eligible tick (`Panda.java:988`), so a second sequence began at S+22.
    The "exactly one PRE_SNEEZE in the window" law was WRONG. Fix:
    first-sequence window [S, S+21] carries exactly one PRE at S / one
    SNEEZE at S+20 (exact); later sequences only constrained by the
    ≥22-tick spacing law (count is RNG) — F1 supersedes to ≥21 (no
    cooldown; canUse re-rolls at S+21). (c) PD5: `set_block`'s admin
    reply (chat.type.admin setblock.success) raced into the summon-success
    window → the summon helper rejected it (D8 pattern). Fix: `steps(b,2)`
    settle after set_block.
D13. SHARD pvdaap_5 RED×2→FIX: (a) PD3: the D12 stagger broke the cascade
    PRECONDITION — `BreedGoal.canUse` requires the animal in love AND a
    FREE in-love partner (`BreedGoal.java:35-42`); a solo in-love panda
    never cascades. Fix: SIMULTANEOUS feeds (mark→poke per panda),
    per-panda ramp anchors, cant_breed law = MULTISET {T_A+3, T_B+3,
    T_A+18, T_B+18} (two emitters × the counter-29/14 law). (b) PD5: the
    cliff-edge roll first branch is RNG-free and fires on the FIRST
    eligible tick (`PandaRollGoal.canUse`, `Panda.java:1061-1071`) — during
    the 5-tick onGround settle, BEFORE the old mark. Fix: mark BEFORE the
    settle (the flag-on row then anchors inside the window).
D14. SHARD 9lfbf96j RED→FIX (parrot PR3): NoAI MOBS HAVE NO GRAVITY —
    `LivingEntity.aiStep` gates `travel(input)` with `isEffectiveAi()`
    (`LivingEntity.java:3317`) and `Mob.isEffectiveAi = !isNoAi()`
    (`Mob.java:1419`): the `{NoAI:1b}` parrot floated frozen at y=72 (zero
    EntityMotion). Fix: summon `{}` — AI-enabled, gravity applies; the
    empty-checkFallDamage law is AI-independent either way.
D15. SHARDS 17o33kcm/1s9oe4vc INCOMPLETE×3→FIX (loot rig name): the shared
    `sword_kill`→`charged_strike`→`approach`→`place` teleports the
    HARDCODED `edge_spawn_support::OP` = "SpawnOp"
    (edge_loot2_support.rs:15,156) — every sword_kill consumer rigs with
    that name. The "TaxLaLootOp" rig → stock answers "No entity was found"
    → the tp echo wait times out (20s) → mutex poison cascade. Fix:
    `OP_LOOT = "SpawnOp"` (per-test servers; no cross-lane conflict).
D16. SHARD nqk5k0ju RED×2→FIX (loot kill damage): bare-hand charged
    strikes (~1-2) leave panda 20 / bear 30 HP alive through 8 strikes
    (parrot 6 HP passed). The module doc always said "the kill is by a
    player sword ... stays unenchanted" — the give was simply missing.
    Fix: `give_plain_sword` helper (plain netherite_sword — the PB4
    furnace_smelt branch stays FALSE: `#minecraft:smelts_loot` is an
    ENCHANT condition; the inventory stack accumulates damage components,
    proving the given sword is the one swinging).
D17. SHARD jtou4fjw RED×3→FIX (give-time sword ItemEntity noise):
    `/give` briefly spawns the sword as an ItemEntity AT the player
    position (panda log t21: AddEntity kind 72 + DATA_ITEM sword; t22
    RemoveEntities). kind 72 = ItemEntity, kind 50 = XP orb (excluded by
    the kind filter). The equip-noise AddEntity fell inside the pre-summon
    window → counted as a drop. Fix: `steps(b,2)` settle + mark `mk` AFTER
    the equip; the drop window opens post-equip (the kill's drop +
    EntityData pairing fall after; the sword entity's AddEntity/RemoveEntities
    before).

C-series: no C-series entries are recorded for this lane; the D/E ledgers
above are the complete correction/exclusion record (source: staging
REPORT.txt).

## Exclusions (mechanism wording)

E1. panda sneeze 1/700 slime-ball gift drop (VanillaGiftLoot/PANDA_SNEEZE
    table) — extreme RNG, not assertable within bounded ticks.
E2. polar bear client-side stand animation/dimension scaling
    (`PolarBear.java:194-229`) — no server packet surface.
E3. parrot shoulder-riding legs — out of trio scope (ride/shoulder
    mechanics belong to the shoulder-riding slice).
E4. HurtByTargetGoal alert-others search-radius law — suite-adjacent (edge
    audit territory); PB2 asserts only the baby target-clear result.
XP. PB4 XP-leg assertion DROPPED per R1 discipline: after one bounded
    attempt, no experience-table datapack could be located in `unz/` to
    derive the orb counts; the fish laws carry the row. Mechanism: XP
    drops come from the mob's experience table (`polar_bear` xp range),
    which has no observable constant in the unz/ corpus we were permitted.
PR3-glide. Parrot glide damping excluded — the edge_phys velocity-law
    family owns that contract; PR3 asserts ONLY the AI-independent
    checkFallDamage law (module scope note, parrot file lines 9-13).

## Open questions and uncertainties

- kind 50 (XP orb) identity is inferred from position/behavior in the loot
  logs, not from a registry constant we could cite; the kind filter excludes
  it either way. Low risk, recorded for the parent.
- PB5 anger band endpoints are behavioral disjunctive brackets (D3); the
  exact end-time capture is unobservable (not synched).
- PD4 sneeze sequence COUNT beyond the first is RNG; only the ≥21t spacing
  law is asserted for later sequences.

## Not yet covered (investigated or known, no test)

- All E1-E4 + XP + PR3-glide items above (each with mechanism wording).
- Looting +1 leg: needs an enchanted sword; out of scope (module doc).
- Bear swim/fish-pickup AI behaviors: no packet-law surface identified.

## Negative / mutation validation evidence

Gate-1: compile-clean (`--features vanilla-likeness`, rustc 1.99.1) +
rustfmt + self-check green (1 passed).

Gate-3 (stock, threads=1, native runner): 16/16 GREEN —
- combat 5/5: `shard-y12tloll` (after PB5b mark-before-send fix).
- panda_genes 5/5: `shard-pl98ljcc` (after D12+D13 fixes).
- parrot_fall 3/3: `shard-6xxa36x9` (after D14; PR3 probe
  `probe-uamvxras` green first).
- loot 3/3: `shard-m03xqnkp` (after D15/D16/D17 fixes).

Gate-2 (smolmc, LAST on final bytes): 16/16 duals RED with the exact mask
wording `SETUP MASK (ENT-edge_polarbear_panda_parrot-01)`, all rc=101 —
combat `shard-7hpe6o6z` (5/5), panda `shard-c3v1jrve` (5/5), parrot
`shard-ml33dato` (3/3), loot `shard-vqtfriep` (3/3); self-check GREEN
`shard-svyu_h_v` (1/1).

Probes (binding ruling 2 — every meta index stock-probed; ALL GREEN):
P-A `probe-jdldzbkq` (idx 15/16, first red → D7); P-B `probe-w8ldd4a3`
(idx 9/21/22); P-C `probe-ihg3dim6` (idx 20 + CLAMP); P-D `probe-mzdx1nx6`
(idx 18/19); P-E `probe-jg96jode` (idx 18 STANDING, reds → D9/D10);
P-F `probe-hcwe79f4` (idx 23, red → D11); PR3 re-probe `probe-uamvxras`.

Gate-4 mutations: 5/5 KILLED (≥4 required), each: baseline target +
baseline control pass → mutant target fails with the specified assertion
→ mutant control passes → source restored; all tokens verified unique
pre-run (no anchor rejections); copy integrity re-verified post-restore
(sha256 prefixes match):
- M1 index chain: `PANDA_UNHAPPY 18→17` — target
  `stock_panda_unhappy_cascade_no_bamboo`, control
  `stock_panda_worried_thunder_sits`, `mutation-n_sk5xot`.
- M2 PD3 multiset: `T+3→T+4` — target same as M1, control
  `stock_panda_baby_sneeze_cascade`, `mutation-xuxloew9`.
- M3 PB cadence band: `[16,24]→[16,19]` — target
  `stock_polarbear_attack_cadence_and_standing_telegraph`, control
  `stock_polarbear_baby_no_retaliation_adult_control`, `mutation-2biq8f32`.
- M4 loot count law: panda bamboo `1→2` — target
  `stock_panda_bamboo_drop_law`, control `stock_parrot_feather_drop_law`,
  `mutation-c9gq869p`.
- M5 PD2 weather window: `130→5` — target
  `stock_panda_worried_thunder_sits`, control
  `stock_panda_gene_pairing_and_health_deviation`, `mutation-fdguvd5x`.

Logs under `.agent-state/agent/runs/{shard-*,mutation-*,probe-*}`.

## Harness issues and requests (ledger-record candidates)

New harness laws discovered in this lane (user will ledger-record):
1. `quiet()` drains events → mark BEFORE send (PB5b; D12a).
2. `BreedGoal.canUse` requires a free in-love partner → simultaneous feeds
   (D13a).
3. Weak-baby sneeze re-triggers → first-sequence window + ≥21t spacing
   law (D12b).
4. `set_block` admin reply race → `steps(b,2)` (D12c; same pattern as D8).
5. `isThundering` quadratic ramp — product of two +0.01/tick levels
   crosses 0.9 at ~95t (D11).
6. NoAI = no gravity (`travel` gated by `isEffectiveAi`) — summon `{}`
   for gravity laws (D14).
7. `sword_kill` rig must be named `SpawnOp` (shared `approach`→`place`
   hardcodes `edge_spawn_support::OP`) (D15).
8. Bare-hand cannot kill 20/30 HP mobs in 8 strikes → give a plain sword;
   plain netherite keeps `furnace_smelt` FALSE (D16).
9. `/give` briefly spawns the item as an ItemEntity at the player position
   (kind 72) → post-equip mark window `mk` (D17).
10. Boolean synched-data accessors pair `MetaValue::Bool` (D7).

No shared-harness edits were made; shared infra (`edge_loot2_support.rs`
OP coupling) was worked around copy-side only (D15).

## Fix round (validator gate-1, 2026-12-19)

- **F1 (MEDIUM)**: PD4 spacing law relaxed ≥22→**≥21** in both windows
  asserts + law comments. unz source guarantees only ≥21: first PRE at S;
  flag clears at S+20; at S+21 `PandaSneezeGoal.canUse` re-rolls with NO
  cooldown (`Panda.java:988`; `canPerformAction` always-true for the
  fixture `:711-713`) → a PRE at S+21 (Δ=21, p≈0.43%/run) is legal.
  Consequence (not a weakening): the first-sequence exact-window filters
  narrowed [ts, ts+21] → **[ts, ts+20]** (ramp/pre_first/end_first) so a
  legal sequence-2 PRE at S+21 is handled by the spacing law instead of
  colliding with the exact asserts. The flags filter stays [ts, ts+21]
  (its asserts are first/first-zero based, provably unaffected).
  Flake bound: 20 consecutive stock repeats of
  `stock_panda_baby_sneeze_cascade` + the family shard re-run
  (evidence paths in REPORT.txt / MANIFEST.txt).
- **F2 (LOW)**: P(miss) constant corrected ≈2.7e-7 → **≈3.6e-11**
  ((249/250)^6000; with the 1/3000 fallback ≈4.8e-12). The 6000-tick
  bound itself stays conservative/sound.
- **Residual (coordinator ruling)**: mask citation refreshed to the
  grep-verified roster facts (26 kinds on current main, `mobs.rs:44-119`;
  21 kinds at base `eb14292`, `:44-99`; trio absent in both). The
  coordinator's "22 kinds / :44-105" figure was stale — superseded by the
  grep verification recorded above.

## Integration notes for the parent

- Registration: 5 mod lines in `entities/mod.rs` after the armadillo block
  (copy-only). Main moved to `8029d64` with a different mod.rs region —
  reconcile the insert region at integration; base `eb14292` stays valid.
- Main checkout untouched except the git-ignored staging dir; uncommitted
  main edits to `scripts/vanilla_likeness/{isolated_copy.sh,test.sh}` are
  intentional local edits — leave intact.
- 13 pre-existing copy warnings (incl. combat MetaValue/m0/m unused) left
  intact.