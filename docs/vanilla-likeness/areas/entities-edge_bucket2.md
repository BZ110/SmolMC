# Fish bucket transfers

**Gate-1 validated — ACCEPT_WITH_RESIDUALS (blocking set EMPTY; automated non-author review, 2026-12-14, NOT independent human review).** Six scenarios with matching stock witnesses plus one packet decoder check (`13` registered tests). These cover the fish branch of M46. Amphibians have separate tests (`edge_tax_amphibian`). The suspicious stew branch of G13 remains open.

| Source | Trigger | Evidence required |
|---|---|---|
| Bucketable.java 35–130 and AbstractFish.java 37–78,129–146 | Try an empty bucket, then a water bucket on the same injured, stationary fish | Rejection leaves the hand unchanged. Capture sends one `NEUTRAL` (source 6) fill sound, removes that entity and yields a single species bucket with health 2, NoAI and PersistenceRequired. |
| EntityType.java 117–129,174–184 and MobBucketItem.java 46–65 | Release the captured stack | New ID and UUID, restored health, NoAI and FromBucket, empty bucket and no release sound sent to the actor. |
| Cod.java 18–20 and Pufferfish.java 58–95 | Plain cod and fully puffed pufferfish | The temporary puff state is absent from the bucket and release pairing. |
| Salmon.java 93–144,157–164 | Small, medium and large salmon | Size component 0, 1 or 2 replaces the random initial size. Pairing omits medium. |
| TropicalFish.java 62–75,147–182,239–255 and DyeColor.java 33,45 | Clayfish with distinct blue base and red pattern | The pattern uses its packed id 1281. Both colours retain their positions in the released variant. |

The protocol test (`bucket_component_boundaries`) checks `CustomData.java:23` network compound framing and `ByteBufCodecs.java:670–676` VarInts. It rejects a scalar in place of a compound and every truncated prefix of each example. It is independent of world startup.

## Validation, defects, and mutation evidence

- **Gate-1 (automated non-author review):** `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY); tightened `source: 6` check on `item.bucket.fill_fish`, docblock line citations, and `packets.rs` `custom_data`/`bucket_entity_data` comment.
- **Gate-2 (SmolMC):** `1 passed; 6 failed; 6 ignored` (`bucket_component_boundaries` passes; all 6 live scenarios fail at `/summon` setup with `commands.summon.failed`).
- **Gate-3 (Live unmodified Stock 26.3):** `6/6 PASSED` (`cod`, `pufferfish`, `salmon_small`, `salmon_medium`, `salmon_large`, `tropical_pattern_and_colors`).
- **Gate-4 (Mutations):** Decoder mutation (single-byte variant IDs) killed `bucket_component_boundaries`; live gameplay mutation (`Some(2)` expected for released pufferfish `PuffState` instead of `None`) killed `stock_pufferfish_loses_puff` (`rc=101`) while companion `stock_cod_health_and_flags` stayed green.

| ID | Class | Test name(s) | Vanilla expectation & source | Observed behaviour | Minimal reproduction |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_bucket2-01 | `MISSING` | All 6 live `edge_bucket2` fish scenarios | `SummonCommand` spawns `cod`, `pufferfish`, `salmon`, `tropical_fish` with NBT | `/summon` fails with `commands.summon.failed` (non-`MobKind` roster mask) | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_bucket2:: -- --test-threads=4` |

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_bucket2:: -- --test-threads=1` (SmolMC) and with `VL_REFERENCE_ROOT="$PWD" ... -- --ignored --test-threads=1` (Stock 26.3).
