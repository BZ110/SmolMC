# Area: entities — edge_tax_cubes (slime + magma_cube), C1–C10

**Status: AWAITING VALIDATION** (author lane; parent integrates alone).
Slice: `edge_tax_cubes_*` in `crates/sessions/src/vanilla_likeness/entities/`
(`edge_tax_cubes_support.rs`, `_size_core.rs`, `_combat.rs`, `_loot_sound.rs`,
`mod.rs` inserts). Base `416ed93f8f36fe1cfcef8a214f34f7f0b993288a`; uniform
mask `ENT-edge_cubes-01`; ALL rows stock-only witnesses (SmolMC has no cube
surface: `/summon` roster lacks slime/magma_cube — replication/mobs.rs:44-99).

## Registration

10 dual! families = 20 test lines (10 `sc_` + 10 `stock_`); stock witnesses
`#[ignore]`d. Self-check: `edge_tax_cubes_support_self_check`.

## Dispositions (C1–C10)

| Row | Test | Verdict | Evidence |
|-----|------|---------|----------|
| C1/C2/C3 size_core | size1_no_split / nbt_ladder / split_chain | GREEN (stock) | probe-jma37ofg 3/3; shard-tn5mtict |
| C4 touch damage | touch_damage_species_contrast | GREEN — re-audit GENUINE | test-5olzxdz8; shard-tn5mtict |
| C5 jump cadence | jump_cadence_sound_bands (v5) | GREEN — counts-only (bands excluded) | test-c73203te; shard-tn5mtict |
| C6 landing squish | landing_squish_sound_variants (v2) | GREEN — landing-edge proof (sounds excluded) | test-cylf16_s; shard-tn5mtict |
| C7 fall/lava contrast | fall_and_lava_immunity_contrast | GREEN — re-audit GENUINE | probe-eitgw7jf; shard-tn5mtict |
| C8 peaceful/despawn | peaceful_refusal_and_magma_despawn | GREEN | test-9zq0jb0e; shard-tn5mtict |
| C9 xp orbs | xp_orbs_size_law_and_player_gate | GREEN | test-32rjbexc; shard-tn5mtict |
| C10 loot size gates | loot_size_gates | GREEN | test-5e60y5v4; shard-tn5mtict |

Gate-3: stock shard 10/10 threads=1 exit 0 (shard-tn5mtict).
Gate-2: smolmc shard exit 101 — passed=1 (self-check), failed=10 uniform
mask reds at support.rs:358 "SETUP MASK (ENT-edge_cubes-01)", ignored=10
(shard-aurv21rn), on FINAL test bytes.
Gate-4: 5/5 mutations KILLED, sources restored, NO anchor rejections:
- M1 clamp ladder `clamp(1,127)`→`clamp(1,126)` (support.rs) — target
  nbt_ladder, control C6 — mutation-ilb4xu8o
- M2 meta-18 `CUBE_IDX_SIZE 18`→`17` — target nbt_ladder, control C6 —
  mutation-8841ay_u
- M3 orb count `orbs.len() 3`→`4` — target C9, control C10 —
  mutation-mfubweyw
- M4 despawn `t_d + 1`→`t_d + 2` — target C8, control C10 —
  mutation-olk00pvw
- M5 hop threshold `800`→`8000` — target C5, control C6 —
  mutation-yvkgkmhs

## Laws (V1–V24 summary)

Full derivations live in `edge_tax_cubes_support.rs` module doc (unz-anchored,
line-cited). Headlines: raw-Size NBT convention (size−1); `actual =
clamp(NBT+1,1,127)`; meta-18 absent iff actual==1; pairing health =
clamp(actual²,1,1024) VALUE vs RAW base split (setBaseValue stores RAW);
max_health base = actual² raw; load health clamped; NoAI cubes HOVER
(gravity gated `isEffectiveAi`, LivingEntity.java:3317-3318); jump loop
R+1 post-decrement cadence (AbstractCubeMob.java:364-395/:157-159,
MagmaCube.java:84-87 ×4); sound laws vol 0.4·size / pitch bands / source
HOSTILE 5; attack sound :245-250; squish transition :127-144 pitch
((r−r)·0.2+1)/0.8 ∈ (1.0,1.5); xp split(5) = {3,1,1}; peaceful refusal +
magma despawn t_d+1; loot size gates + looting.

## Reference-server observations that overrode unz-derived assertions

**RETRACTION NOTE**: `scripts/vanilla_likeness/reference_server.py` launches
REAL vanilla 26.3 (Java, `.tools/mc-26.3/`) — NOT a reimplementation. The
"divergence A/B/C → DEFECT-FLAG" framing (cap-3 ledger section) is therefore
WRONG as stated: the observations are real vanilla behavior; my unz
DERIVATIONS were incomplete. Empirical exclusions stand; the defect framing
must be retracted by the parent ledger owner. Open derivation questions:
- **A (sound)**: summoned cubes' jump/squish sounds not observed on the
  wire at test ranges while the harness capture is global (natural-layer
  sounds at y≈512 captured ~448 blocks away). Unresolved capture/range
  semantics — sound-band assertions excluded; natural-layer sounds
  nonetheless corroborate the volume/pitch laws.
- **B (targeted-no-jump)**: targeted on-player summons never jumped
  (test-8vj8cyb7) — chase/div3 cadence untestable.
- **C (cadence)**: idle hop intervals observed 2×(unz R+1)+10 (known
  individual 62; natural even gaps [32,70]; magma 104/128). My unz trace
  missed a gating term (likely airborne-tick exclusion from the delay
  decrement — UNVERIFIED). Bands excluded; counts asserted instead.

## Re-audit verdicts (parent directive, binding)

- C4 GENUINE: natural slimes cannot attack the player (y≈512 vs y=64) →
  zero natural attack-sound sources; attack sounds temporally coupled to
  my player's DamageEvents; attack path (:245-250) alive for summons.
- C6 FALSE GREEN → FIXED v2: old per-variant ≥1 sound assertions had no
  position/entity filter (natural contamination possible under global
  capture). v2 asserts the landing edge (on-ground false→true transition
  at packet-embedded id — attribution-proof) + sound laws EXCLUDED with
  mechanism + natural corroboration cited.
- C7 GENUINE: entity-id-tied hit_ticks/healths only; zero sound dependency.

## Exclusions (mechanism wording)

sulfur_cube; egg-use [H]; client-only echoes; doHurtTarget [H]; worldgen;
frog-kill branches; targeting rows; aggressive jump ÷3 (divergence B);
other tag families; breeding negative; jump position integration;
C5 sound bands (A) + interval bands (C, inversion table in D-ledger);
C6 squish sound variants (A); tiny-variant negative row (getSize() is the
ACTUAL size — always true); C4 cooldown-window law (stamp granularity;
cited not asserted); unexplained fast-hit law (OPEN — do NOT author from
it; PlayerCombatKill death observed, bypasses_cooldown.json EMPTY).

## Harness traps (recorded for future lanes)

- `Event.id` = PROTOCOL packet id, NOT entity id (entity ids live inside
  packet variants).
- Sound capture semantics unresolved (global-looking: y≈512 natural sounds
  captured) — any sound assertion needs attribution proof.
- Console `give` component syntax: `[enchantments={"minecraft:looting":1}]`
  (NOT `enchantment={levels=...}` — "Unknown item component" observed).
- Rig player-name typos ("CubeXpOp"/"CubeLootOp" vs "CubXpOp"/"CubLootOp")
  → "No player was found" → mutex POISON cascade (stock.rs:918) masking
  the root cause.

## Open items

1. Parent: retract/replace the cap-3 "DEFECT-FLAG" framing (real vanilla
   server; derivation gaps — see RETRACTION NOTE).
2. Parent: resolve harness sound-capture semantics (A) + the cadence
   gating term (C) before any future sound/cadence lane.
3. Unexplained fast-hit law (~1 hit/tick vs cited hurtServer cooldown
   :1293-1307) — OPEN, flagged, not authored from.
4. mod.rs inserts apply cleanly on main HEAD eb14292 (zero diff to
   entities/mod.rs and no edge_tax_cubes_* files in main — verified).