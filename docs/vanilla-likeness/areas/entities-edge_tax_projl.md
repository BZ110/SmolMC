# Entities edge slice: projectiles + AreaEffectCloud (`edge_tax_projl`)

EXPAND/AUDIT lane (test-only, staging-only). Copy `/tmp/vl-work/ent-projl`
@ base `725da6f7b3fbf5f020328c4c8457944aacde2dff`; mask `ENT-edge_projl-01`.
**All authored tests remain AWAITING VALIDATION — parent integrates alone.**

Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_projl -- --test-threads=4`.
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_projl -- --ignored --test-threads=1`
(T1/T2 are long exact-tick cases ~1210 ticks — threads=1 mandatory; every
other stock witness tolerates 2). Expectations come only from `unz/`.

Modules (all under `crates/sessions/src/vanilla_likeness/entities/`; 6 mod
lines in `mod.rs`:293-298):

| File | Lines | Content |
| --- | --- | --- |
| `edge_tax_projl_support.rs` | 334 | mask/constants (`AEC_RADIUS` 8, `AEC_WAITING` 9, `AEC_PARTICLE` 10, `ARROW_IN_GROUND` 10, `TRIDENT_LOYALTY` 11, `TRIDENT_FOIL` 12, `BOTTLE_ITEM` 8, `ORB_VALUE` 8), `require_cloud_surface` (mask panic), `meta_rows`/`removed_at`/`added_of_kind` readers, `stock_witness!`/`projl_dual!` macros, `edge_tax_projl_support_self_check` (index chain + C1 f32 ladder bits) |
| `edge_tax_projl_probe.rs` | 439 | 5 PROBE-GATED index witnesses P1-P5 (green on first execution) |
| `edge_tax_projl_cloud.rs` | 248 | C1 radiusPerTick discard, C2 default waiting/persist (masked duals) |
| `edge_tax_projl_trident.rs` | 240 | T1 summon pickup/despawn (stock-only), T2 thrown despawn disjunction (TRUE dual) |
| `edge_tax_projl_spectral.rs` | 115 | S1 glow ladder rungs 50/100 (stock-only, player victim) |
| `edge_tax_projl_bottle.rs` | 193 | X1 shatter-award orb values (TRUE dual) |

## Coverage

| Mechanic | Vanilla source (`unz/`) | Tests | Boundaries / variants |
| --- | --- | --- | --- |
| Arrow/trident IN_GROUND pairing | `world/entity/projectile/arrow/AbstractArrow.java:69/:146` (BOOLEAN index 10); probe P1 | P1, T1, T2 | `Bool(true)` pairs at the embed tick E |
| Trident LOYALTY/FOIL indices | `world/entity/projectile/Trident.java` data indices 11/12; probe P2 (plain-map enchantments NBT `{"minecraft:loyalty":3}` — `ItemEnchantments.CODEC` unboundedMap) | P2 | idx-11 Byte(3) pairs ×2; idx-12 absent at summon |
| AEC radius/waiting/particle indices + transitions | `world/entity/AreaEffectCloud.java:36-38,215-237,353-388`; probe P3 | P3, C1, C2 | idx-8 Float pairs ×2 (3.0→1.0 NBT); idx-9 [(T+1,true),(T+20,false)] (B-D3 first-tick) |
| Bottle item pairing | `world/item/ItemStack.java` — NO value equality (no equals/hashCode) → reference identity → always dirty; probe P4 | P4, X1 | idx-8 Stack pairs ×2 (plain + potion) |
| Potion contents re-apply (Q2) | `world/item/alchemy/PotionContents.java:47/:112`; probe P5 | P5 | `{potion:"minecraft:slowness"}` → slowness (0,1800) @T+20/T+40 |
| C2 default cloud waiting/persist | `AreaEffectCloud.java:87-89` (Radius 3.0 default-equal → no idx-8 rows), `:127-136` `updateParticle` overwrites DEFAULT_PARTICLE (-1) with `ColorParticleOption(ENTITY_EFFECT, ARGB.opaque(BASE_POTION_COLOR=-13083194))` (`PotionContents.java:47/:112`) → dirty → idx-10 pairs ×2 (kind 28, data [255,56,93,198]); `:216` Duration -1 never discards | `stock_edge_tax_projl_cloud_default_waiting_persist` | idx-8 empty; idx-10 == 2 rows; idx-9 [(T+1,true),(T+20,false)]; no removal through T+200 |
| C1 radiusPerTick discard (f32-exact) | `AreaEffectCloud.java:227-237` — `radius += radiusPerTick; if (radius < 0.5F) discard` STRICT `<`, preempts the pairing row | `stock_edge_tax_projl_cloud_radius_per_tick_discard` | 1.0f + (-0.1f)×k: kept [0.9, 0.79999995, 0.6999999, 0.5999999] @T+20..T+23 (IEEE-exact, self-check pins bits); 5th 0.4999999 < 0.5 → RemoveEntities at T+24, NO idx-8 row there |
| T1 summoned-trident pickup/despawn | `AbstractArrow.java:86` ctor pickup DISALLOWED; `playerTouch` (:744-752) + `tryPickup` (:754-766) ordinal 0 → false; `tickDespawn` (:395-399) `life >= 1200` counts only while inGround (:212) | `edge_tax_projl_trident_summon_pickup_despawn` (stock-only) | idx-10 Bool(true) @E; 8-tick shake + teleport-onto: zero TakeItem/removal; RemoveEntities in [E+1199, E+1202]; zero item/orb drops whole scene |
| T2 thrown-trident despawn disjunction | `TridentItem.releaseUsing` (>= 10 use ticks, power 2.5); `setOwner(Player)` (:722-731) promotes DISALLOWED→ALLOWED; `tickDespawn` discards at life 1200 regardless of pickup | `edge_tax_projl_trident_thrown_despawn_1200 / stock_edge_tax_projl_trident_thrown_despawn_1200` (TRUE dual) | one thrown trident; idx-10 @E; RemoveEntities [E+1199, E+1202]. Combat lane (`combat/edge_proj_trident.rs`) owns trident combat laws — asserts none of this (dedup verified) |
| S1 spectral glow rungs | `world/entity/projectile/arrow/SpectralArrow.java:19-20` DEFAULT_DURATION 200, `:54` `getIntOr("Duration", 200)`; `doPostHurtEffects` (:43-48) `MobEffectInstance(GLOWING, duration, 0)`; `onHitEntity` (:536-538) discards non-piercing arrow; packet rides the VICTIM PLAYER's own connection (`ServerPlayer.java:1850-1853`, NOT tracker-broadcast — cited by `edge_proj3_stock.rs:975/:1172-1175`) | `edge_tax_projl_spectral_glow_duration_50 / _100` (stock-only) | exactly one UpdateMobEffect(glowing, 0, D) on the player at the hit; arrow RemoveEntities within [hit, hit+10]; default rung 200 CITED from `combat/pvp_ammo.rs:484` (memo exclusion) |
| X1 shatter-award orb values | `world/entity/ExperienceOrb.java:357-358` greedy ladder {1,3,7}; DATA_VALUE set in ctor (non-default → dirty → pairs ×2, B-D2) | `edge_tax_projl_bottle_shatter_award / stock_edge_tax_projl_bottle_shatter_award` (TRUE dual) | each orb idx-8 == two Int rows on the spawn tick, values from {1,3,7} |

Self-check (plain `#[test]`): `edge_tax_projl_support_self_check` — index
chain (`entity_base + 2 == ARROW_IN_GROUND`, :279-281) + C1 f32 ladder bits
([3f666666, 3f4ccccc, 3f333332, 3f199998] kept, 3efffffd discarded).

## D-ledger (re-derivations + harness traps; probe-red discipline)

- **D1** `start_paused` trap: the stock side of a witness macro must be a
  plain `#[tokio::test]`; `start_paused` burns the `Stock::quiet()` op-gate.
- **D2** ItemStack has NO value equality → always dirty → bottle idx-8 pairs
  Stack twice (P4).
- **D3** plain-map enchantments NBT: `{"minecraft:loyalty":3}`, NOT
  `{levels:...}` (`ItemEnchantments.CODEC:33-34` unboundedMap; P2).
- **D4** Q2 UNBLOCKED: `potion_contents {"potion":"minecraft:slowness"}` →
  slowness (0,1800) @T+20/T+40 (P5).
- **D5** C1 ladder TRUTH: 4 kept applications (T+20..T+23), 5th (0.4999999)
  discards at T+24; earlier "five kept" claims WRONG (direct f32 computation).
- **D6** C2 particle TRUTH: default cloud PAIRS idx-10 twice —
  `updateParticle` overwrites the -1 default with
  `ARGB.opaque(BASE_POTION_COLOR=-13083194)`; observed kind 28, data
  [255,56,93,198].
- **D7** X1 orb DATA_VALUE pairs twice at spawn (pairing + dirty resend).
- **D8** `tick step N` stamp smear: `step_bulk` stamps EVERY packet with the
  bulk-END `fixed_tick` (harness pump reads `fixed_tick` at receive) —
  exact-tick windows must be measured PER TICK (bulk to just before the
  window, then `tick(1)` loop).
- **D9** GLOW observability: UpdateMobEffect travels ONLY on the affected
  player's own connection; a MOB victim never emits it (glow = shared flag 6
  only, `LivingEntity.java:942-948`; harness MoveEntity decode reads
  `props & 1` only, `packets.rs:1776-1780`) → S1 targets the rig player.
- **D10** point-blank overlap does NOT trigger arrow collision — approach
  geometry with real Motion required (0.8 blocks short, Motion 0.5/t).
- **D11** self-check index chain: `entity_base + 2 == ARROW_IN_GROUND`.
- **D12 (R1 note)**: T1's embedded trident keeps emitting MoveEntity rows —
  `on_ground` on those rows is an available positive-evidence signal for the
  embed state; the current row relies on the motion stop + idx-10 pairing
  only (noted, not asserted — bounded scope).
- **D13 (R3 note)**: S1's removal check is window-bounded ONE-SIDED
  ([hit, hit+10]); a pre-hit removal would instead surface as the glow
  await timing out — the window only catches post-hit discards.

## Exclusions (dedup verified, mechanism wording)

- Trident COMBAT laws (damage, crit, loyality return flight) — owned by the
  combat lane (`combat/edge_proj_trident.rs`); this lane asserts ONLY the
  pickup-ALLOWED despawn disjunction (T2), which that file does not touch.
- Spectral glow default rung 200 — CITED from `combat/pvp_ammo.rs:484`
  (player-victim dual); S1 authors only the NBT-`Duration` rungs 50/100.
- Arrow-vs-player damage/pickup matrices — `projectile_matrix.rs` (cited for
  the [embed+1199, embed+1202] window precedent, :149-197).
- AEC persistence/reload path — `edge_persist2_stock.rs:485-684`
  `persist_displays_interaction_cushion_and_area_effect_cloud` (UUID + wire
  metadata across restart, finite cloud Radius 2.70 reload, discard after
  remaining 35 ticks) — CITED, re-executed green in-copy
  (`shard-l1hbgjs3`, 1/1 exit 0) before crediting (memo risk #8). C1/C2
  assert the LIVE serverTick laws (waiting window, per-tick discard, derived
  particle) — disjoint from the persistence path.

## Defects (AUTHORING §6 classes)

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh <test path>`.

| ID | Class | Test | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| PROJL-D1 | `MISSING` | `edge_tax_projl_trident_thrown_despawn_1200` (smol side) | thrown non-loyalty trident grounds, pairs idx-10, despawns at in-ground life 1200 (`AbstractArrow.java:395-399/:212`) | **grounding law missing** — the trident surface EXISTS (gate-2 log: spawn velocity [0, -0.2, 2.4], flies, removed at t40 without grounding), but the in-ground pairing + life-1200 despawn law was NOT observed within 60 ticks (`shard-92xtv2b9`) |
| PROJL-D2 | `MISSING` | `edge_tax_projl_bottle_shatter_award` (smol side) | shattered bottle awards exp orbs with DATA_VALUE from {1,3,7} (`ExperienceOrb.java:357-358`) | no bottle-orb surface — "the bottle shatters" not observed within 60 ticks (`shard-92xtv2b9`) |
| (mask) | — | C1/C2 smol sides | n/a — masked by design | SETUP MASK `ENT-edge_projl-01`: `/summon` has no `area_effect_cloud` MobKind (replication/mobs.rs roster; commands/handlers.rs:1321) — expected red, not a defect report |

## Gate ledger

- gate-1 PASS (rustfmt + check clean, rustc 1.99.1 edition 2024).
- gate-3 PASS 12/12 stock threads=1 (`shard-euhewwah`, 322 s, exit 0).
- gate-2 smolmc final bytes (`shard-92xtv2b9`, rc=101): self-check green;
  C1/C2 masked reds (token); T2/X1 defect reports PROJL-D1/D2; shape
  pre-documented in REPORT.txt before the run.
- gate-4 PASS 4/4 KILLED (expectation-constant forms, unique anchors,
  mutation-invariant controls): M1 C1 ladder boundary `mutation-7gk9nq5k`;
  M2 C2 particle color `mutation-r2jsvqoc`; M3 X1 pair count `mutation-w825_5mb`;
  M4 T1 window bound `mutation-41qcp8p6`. All `mutation_source_restored=true`;
  disk sha256 re-verified against the runner overlay (MANIFEST).
- Staging: `.agent-state/agent/runs/projl-gates/` (REPORT.txt, MANIFEST,
  witnesses/).

Status: **AWAITING VALIDATION** (fresh non-author review + parent integration).