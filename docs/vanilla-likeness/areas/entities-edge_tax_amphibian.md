# Amphibian interactions and lifecycle

**Gate-1 validated — ACCEPT_WITH_RESIDUALS (blocking set EMPTY; automated non-author review, 2026-12-15, NOT independent human review).** Seventeen paired scenarios and two arithmetic checks (`36` registered tests). Each row has a SmolMC test and a stock witness with the same body. The Rust modules contain the full paths, interaction setup, timing derivations and protocol fields. Source paths below are relative to the matching 26.3 server and common sources.

## Source and observations

| Row | Source and branch | Setup and expected observation |
|---|---|---|
| A1–2 | `animal/axolotl/Axolotl.java:193–203,281–302` | Dry AI-on animal loses one air per tick. Immersion restores the maximum of 6000 once. |
| A3 | `Axolotl.rehydrate`, `LivingEntity.java:455–457,609–610`, `AbstractThrownPotion.java:137–147` | With AI disabled, subtract the matched dry control's recovery of four per tick. The interior subjects gain exactly 1800 or clamp at 6000. Require positive control traffic after impact. |
| A4–5 | `Axolotl.java:397–437`, `PlayDead.java:14–32`, `ValidatePlayDead.java:12–30`, `HurtBySensor.java:19–39` | Attack five silent candidates. Confirm subsequent player damage on the triggered animal. Check healing, sound suppression and resumption. In the separate duration case, require the flag to clear 199 ticks after activation. |
| A6–7 | `Bucketable.java:34–128`, `MobBucketItem.java:46–65`, `Axolotl.java:451–472,531–533,588–590` | Capture a juvenile and release it. Inspect the variant, baby flag, health and origin. Beyond the despawn limit the ordinary control must disappear in the observation window and the bucket animal must remain. |
| A8 | `Axolotl.getAmbientSound`, `Tadpole.getAmbientSound`, `Mob.baseTick` | Compare wet and dry idle sounds and their spacing with the silent tadpole. |
| F1–3 | `Frog.java:317–325`, `ShootTongue.java`, `tags/entity_type/frog_food.json` | Check prey ID, pose, sounds, attack attribution and removal at tongue tick +7, then target clear and standing at +8. Reject a cow and a size-two slime. Reposition the same frog after the negative window to limit wandering. |
| F4 | `Frog.java:306–308` | Compare the five-point fall reduction with a cow at matched heights. |
| T1 | `Tadpole.java:104–110,235–256`, `Mob.java:1353–1359`, `ServerEntity.java:317–328` | At age 23999, the next step pairs the frog before removing the tadpole. Check packet order even when the tick is equal. |
| T2–3 | `Tadpole.java:160–176,219–237`, `AgeableMob.java:277–279` | Compare age differences on three feeds with 2380, 2160 and 1920, then exercise age locking, cooldown and resumption. |
| T4 | `Tadpole.java:121–124,173–201` | After the dandelion resets age, restore age 12345 while locked. Release must preserve both through 50 ticks. The no-op origin setter leaves index 16 omitted. |
| T5 | `Tadpole.java:262–264`, `LivingEntity.java:1664`, empty tadpole loot table | Require six attributed hits and removal before evaluating the no-orb and no-item checks. |

## Review, defects, and validation status

- **Gate-1 (automated non-author review):** `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY). Verified all 17 paired scenarios and 2 offline checks against `unz/`; updated `T1` docblock wording to match the `-0.1` center-preserving `fudgePositionAfterSizeChange` shift.
- **Gate-2 (SmolMC):** `2 passed; 17 failed; 17 ignored` (`tadpole_feed_increment_matches_source_arithmetic` and `play_dead_trigger_lattice` pass; all 17 live scenarios fail uniformly at `/summon` setup with `commands.summon.failed`).
- **Gate-3 (Live unmodified Stock 26.3):** `17/17 PASSED` (`8/8` axolotl, `5/5` tadpole, `3/4` frog on initial run + `F3` `stock_frog_tongue_size_gate_rejects_large_cube_accepts_small` re-run `1/1 PASSED` after adding `TONGUE_WINDOW_PHASE2 = 300` for Phase-1 `RandomStroll` `WALK_TARGET` persistence across `/tp`).
- **Gate-4 (Mutations):** Mutating `T1` `t_add` expectation from `t0 + 1` to `t0 + 2` killed `stock_tadpole_becomes_frog_at_24000_age_with_grow_up_sound` (`rc=101`) while companion `stock_frog_fall_damage_is_five_less_than_control` stayed green.

| ID | Class | Test name(s) | Vanilla expectation & source | Observed behaviour | Minimal reproduction |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_tax_amphibian-01 | `MISSING` | All 17 `edge_tax_amphibian_*` scenarios | `SummonCommand` spawns `axolotl`, `frog`, `tadpole` with NBT | `/summon` fails with `commands.summon.failed` (non-`MobKind` roster mask) — **SUPERSEDED for the 8 axolotl rows by the U6 section below (2026-12-20)**; frog/tadpole legs + A7/A8 remain masked | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_amphibian_ -- --test-threads=4` |

## U6 unmask wave (2026-12-20, author — AWAITING VALIDATION)

Scope: the 8 axolotl rows (`edge_tax_amphibian_axolotl.rs`), unmask candidate #11 of
`.agent-state/SCOUT_UNMASK_MEMO.md`. Base pin: main `1f246bd` (memo cites mapped at
`e9f2c1b` — all re-verified at the pin; see `.agent-state/agent/runs/unmask-u6-gates/MANIFEST.md`).
Isolated copy `/tmp/vl-work/ent-unmask-u6`. Edits are COMMENT-ONLY (assert parity 59/59 +
5/5, assert lines byte-identical; mask ID ENT-edge_tax_amphibian-01 unchanged).

**Surface re-verification at `1f246bd`**: roster = 39 kinds (`mobs.rs` enum :44-172,
`from_name` :175-219); Axolotl rostered (:109/:199, NOT hostile — no peaceful refusal);
`/summon` NBT now parsed (`handlers.rs:1514-1531`: equipment/body/stand/hang/veh/creeper/
owner/NoAI/uuid/health/anger/**Air :1529**/Moistness :1530); roster-miss refusal `handlers.rs:1506`.
Still dropped: Silent, Variant, Age, **FromBucket**, Fire, home_radius, home_pos.
Mob dry-out DAMAGE implemented (`mobs.rs:2266-2300`) but the mob air value is NEVER
wire-synced (pairing `mobs.rs spawn_packets` :1002-1058 — no index 1; no in-water reset).
No play-dead / Bucketable / rehydrate concepts (grep-verified). Frog/tadpole ABSENT
(Ruling C stands).

**Stock-first gate**: 8/8 axolotl stock witnesses PASS (threads=1, rc=0, 812.27 s,
exact named results — `shard-o3k_o34a`; evidence copied to
`.agent-state/agent/runs/unmask-u6-gates/witnesses/`).

**Per-row outcomes (dual-flip by NAME; flips = 8 reds at the summon setup → 8 reds at
real assertions/setup masks; no pass→fail flips):**

| Row | Test (smolmc name) | Outcome at `1f246bd` | Class |
|---|---|---|---|
| A1 | `axolotl_air_supply_wire_decrements_on_dry_land` | UNMASKED → runs; fails at the 30-update air stream (mob air never wire-synced; plain summon leaves air = None, `mobs.rs:1196`) | MISSING (defect red) |
| A2 | `axolotl_air_resets_to_max_in_water_once` | UNMASKED → runs; fails at the pairing-air anchor (Air NBT parsed `handlers.rs:1529` but never synced; no water reset `mobs.rs:2269`) | MISSING (defect red) |
| A3 | `axolotl_rehydrate_splash_water_clamped_at_max` | UNMASKED → runs; fails at the pairing anchors (air never synced; rehydrate absent; splash throw itself LIVE `combat.rs:7821-7900`) | MISSING (defect red) |
| A4 | `axolotl_play_dead_trigger_heal_and_ambient_suppression` | UNMASKED → runs; schedule panics at its lattice bound (no play-dead; index 19 never appears). Secondary limit: Silent:1b dropped (`handlers.rs:1514-1531`) | MISSING (defect red) |
| A5 | `axolotl_play_dead_duration_exactly_199_ticks` | UNMASKED → runs; same surface as A4 (schedule panic) | MISSING (defect red) |
| A6 | `axolotl_bucket_round_trip_preserves_variant_and_baby` | UNMASKED → runs; fails at the capture discard (no Bucketable/mob-capture; scene builds, poke executes). Secondary limits: Variant:2/Age:-24000 dropped | MISSING (defect red) |
| A7 | `axolotl_from_bucket_nbt_blocks_instant_despawn` | **RE-MASKED** (U2 ruling): setup requires `FromBucket:1b`, which the SpawnMob field list drops (`handlers.rs:1514-1531`; Air precedent :1529 shows explicit keys) — never executes a real assertion | SETUP MASK (re-mask, mechanism cited) |
| A8 | `axolotl_ambient_variants_water_air_and_tadpole_null` | **RE-MASKED**: third summon `minecraft:tadpole` refused (`handlers.rs:1506` — absent from the 39-kind roster; Ruling C) — row never executes; tadpole null-ambient negative is part of this row's contract | SETUP MASK (re-mask, mechanism cited) |

Frog (4 rows — validator U6 F-1 fold; was miscounted 5) + tadpole (5 rows) legs: STAY MASKED (kinds absent at `1f246bd`; Ruling C).
The 2 arithmetic self-checks unaffected.

Gates: gate-1 compile + rustfmt (copy toolchain); stock-first 8/8 above; smolmc run on
FINAL bytes (expected shape pre-registered in `unmask-u6-gates/REPORT.txt`); NO gate-4
mutation round (pre-existing stock-backed law rows). All rows remain AWAITING VALIDATION.

Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_amphibian_ -- --test-threads=1`. For stock use the same filter with `VL_REFERENCE_ROOT="$PWD" ... -- --ignored --test-threads=1`.
