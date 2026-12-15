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
| ENT-edge_tax_amphibian-01 | `MISSING` | All 17 `edge_tax_amphibian_*` scenarios | `SummonCommand` spawns `axolotl`, `frog`, `tadpole` with NBT | `/summon` fails with `commands.summon.failed` (non-`MobKind` roster mask) | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_amphibian_ -- --test-threads=4` |

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_amphibian_ -- --test-threads=1`. For stock use the same filter with `VL_REFERENCE_ROOT="$PWD" ... -- --ignored --test-threads=1`.
