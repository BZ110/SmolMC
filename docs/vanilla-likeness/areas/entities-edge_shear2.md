# Snow golem and bogged shearing

**Gate-1 validated — ACCEPT_WITH_RESIDUALS (blocking set EMPTY; automated non-author review, 2026-12-14, NOT independent human review).** Six scenarios (`12` registered tests) share the same assertions across SmolMC and opt-in stock 26.3, using `edge_interact_support::refresh_hand` for authoritative hand snapshots. The test module requires no production, fixture, or dependency changes. The earlier sheep tests in `ai_deep` cover a different accessor and loot table. Snow golem construction in `mobs_deep` does not check the interaction.

## Source and coverage

Paths refer to `unz/net/minecraft` or the matching `unz/data/minecraft` trees. Each row uses the test names in `entities::edge_shear2` and their `stock_` counterparts.

| Source | Branch and setup | Observable | Cases | Status |
| --- | --- | --- | --- | --- |
| `world/entity/animal/golem/SnowGolem.java:49-51,73-87,151-196`, `loot_table/shearing/snow_golem.json` | Ready default, stick, fresh shears, repeat, separately loaded `Pumpkin:0b` | Only success sets byte 16 to 0 and drops one carved pumpkin at eye height | `snow_golem_single_use` | Stock PASS; SmolMC MISSING |
| `world/entity/monster/skeleton/Bogged.java:34-36,47-91,135-149`, `loot_table/shearing/bogged.json` | Ready default, stick, fresh shears, repeat, separately loaded `sheared:1b` | Only success sets boolean 16 to true and drops two individual mushrooms at bounding-box height | `bogged_single_use` | Stock PASS; SmolMC MISSING |
| `world/item/Items.java:1555`, `Item.java:452-456`, `ItemStack.java:438-480,506-521` | Unenchanted survival shears, damage 0 or 237 of 238 | Damage 1 or empty hand respectively. Both interactions retain the full species-specific drop, sound and metadata contract | Both `*_single_use` and `*_last_durability` | Stock PASS; SmolMC MISSING |
| `world/level/GameType.java:68-79`, `world/entity/player/Player.java:1282`, `ItemStack.java:467-469` | Creative grants infinite materials | Same successful shear and drops, damage stays 0 | Both `*_creative` | Stock PASS; SmolMC MISSING |

## Observation details

The operator stands two blocks horizontally from a stationary target. The main-hand packet passes through `ServerGamePacketListenerImpl.java:2126`, `Player.java:800` and `Mob.java:1224`. Neither the stick nor the shears take the name-tag or spawn-egg branches. The fresh cases establish a positive interaction on the same target between the two negative checks. Each interaction requests an inventory snapshot and checks that the target stays tracked. A separate already-sheared summon exercises the nondefault pairing path.

Both species call the entity overload of `Level.playSound` with null exclusion. `ServerLevel.java:1131-1142` and `PlayerList.java:670-684` therefore include the nearby actor. `SoundSource.PLAYERS` has ordinal 7 and `ClientboundSoundEntityPacket.write` encodes the target ID followed by volume and pitch, each 1.0. The test rejects a positional sound in its place.

`LivingEntity.java:1727-1741` sends each loot result through a separate callback. `LootPool.addRandomItems` independently selects each roll, so the bogged may drop two of the same colour. `LootTable.java:132-141` collects those rolls without merging. `Entity.java:2430-2443` promotes the species-specific float offset to double. `EntityTypes.java:179,315` supplies 1.99F for bogged height and 1.7F for snow golem eye height. The tests use the original AddEntity double coordinates and initial item metadata, avoiding later motion and merging.

## Execution, defects, and mutations

Run from the repository root with its offline toolchain active and the stock installation available:

```sh
scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_shear2:: -- --test-threads=1
VL_REFERENCE_ROOT="$PWD" scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_shear2:: -- --ignored --test-threads=1
```

- **Gate-1 (automated non-author review):** `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY).
- **Gate-2 (SmolMC):** `0 passed; 6 failed; 6 ignored` (all 6 fail uniformly at `/summon` setup with `commands.summon.failed`).
- **Gate-3 (Live unmodified Stock 26.3):** `6/6 PASSED`.
- **Gate-4 (Mutations):** Mutating `Subject::Bogged` drop rolls from `2` to `1` killed `stock_bogged_single_use` (`rc=101`) while companion `stock_snow_golem_single_use` remained green.

| ID | Class | Test name(s) | Vanilla expectation & source | Observed behaviour | Minimal reproduction |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_shear2-01 | `MISSING` | All 6 `edge_shear2` scenarios | `SummonCommand` spawns `snow_golem` and `bogged` with NBT | `/summon` fails with `commands.summon.failed` (non-`MobKind` roster mask) | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_shear2:: -- --test-threads=4` |

This covers M43 and the bogged branch of M44 only. Copper golem antenna equipment, sulfur cube body equipment, mooshroom shearing, dispenser activation, vibration listeners and mushroom colour frequencies remain outside this slice.
