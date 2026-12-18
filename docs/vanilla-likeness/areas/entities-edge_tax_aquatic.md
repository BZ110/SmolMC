# Area Validation: `entities::edge_tax_aquatic_*`

- **Status:** Automated Review Complete (Gate 1–4 verified; **automated non-author review, NOT independent human review**; `edge_tax_aquatic_fish_puffer` re-verified on Stock 26.3 and SmolMC after the final reach fix; whitespace formatted with `rustfmt --edition 2024` prior to commit)
- **Scope:** Full 26.3 behavioral & wire taxonomy coverage for Turtle, Squid, GlowSquid, Dolphin, Pufferfish, Fish non-bucket mechanics (`cod`, `salmon`, `tropical_fish`), and 26.3 Nautilus / ZombieNautilus (`13` dual scenarios = `26` test registrations).

## Vanilla Source Citations (`unz/`)

- **Base Hierarchy:** `Entity.java:257-271` (`SHARED_FLAGS=0`, `AIR_SUPPLY=1`), `LivingEntity.java:184-190,438-457` (`HEALTH=9`), `AgeableMob.java:30-31,202,277-279` (`DATA_BABY_ID=16`, `AGE_LOCKED=17`, `getSpeedUpSecondsWhenFeeding`, `forcedAgeTimer=40`), `TamableAnimal.java:42-43` (`DATA_FLAGS_ID=18`, `DATA_OWNERUUID_ID=19`), `TickRateManager.java:72-74`.
- **Turtle:** `world/entity/animal/turtle/Turtle.java:71-72,114-142,212-296,378-471` (`HAS_EGG=18`, `LAYING_EGG=19`, `home_pos`, `TurtleBreedGoal`, `TurtleLayEggGoal`, `canBeLeashed=false`, `thunderHit`), `world/level/block/TurtleEggBlock.java:131-136` (`LevelEvent(2012, pos, 15)`), `data/minecraft/loot_table/gameplay/turtle_grow.json`, `entities/turtle.json`.
- **Squid / GlowSquid:** `world/entity/animal/squid/Squid.java:52,66-97,185-213` (`lastHurtByMob != null` ink burst, 30 velocity particles, vol `0.4F`), `GlowSquid.java:28,41-108` (`DATA_DARK_TICKS_REMAINING=18`, `setDarkTicks(100)`), `AgeableWaterCreature.java:38-57`.
- **Dolphin:** `world/entity/animal/dolphin/Dolphin.java:77-88,119,197-316,366-511` (`GOT_FISH=18`, `MOISTNESS_LEVEL=19`, air `4800`, moistness `2400`, `DolphinSwimWithPlayerGoal` 10-block acquire / 16-block persist), `Entity.java:576-578,1763-1770`, `ServerboundPlayerCommandPacket.java:60` (`START_SPRINTING=1`, `START_RIDING_JUMP=3`).
- **Pufferfish & Fish:** `world/entity/animal/fish/Pufferfish.java:34-60,81-90,104-252` (`PUFF_STATE=17`, creative + `#not_scary_for_pufferfish` gates, 40-tick puff/deflate, `ClientboundGameEventPacket.PUFFER_FISH_STING=9` on players vs `entity.puffer_fish.sting` on mobs), `AbstractFish.java:37-126`, `WaterAnimal.java:40-74`, `Salmon.java:37-99,138-183` (`DATA_TYPE=17`), `TropicalFish.java:49-87,239-299` (`DATA_ID_TYPE_VARIANT=17`).
- **Nautilus & ZombieNautilus (26.3):** `world/entity/animal/nautilus/AbstractNautilus.java:75-115,145-147,261-273,300-479,522-524` (`DASH=20`, `1/3` tame roll, `pufferfish_bucket` -> `water_bucket`, `BREATH_OF_THE_NAUTILUS` pause-not-refill + mod-40 refresh, `dashCooldown=40`), `Nautilus.java:27,47-151` (`dry_out`), `ZombieNautilus.java:42-183` (`DATA_VARIANT_ID=21`, `canBeABaby=false`, `sunProtectionSlot=BODY`), `MobEffectUtil.java:48-54`, `ArmorMaterials.java:15`, `Mob.java:536-568,631-670`, `ClientboundMountScreenOpenPacket.java:15-31` (`0x2a`), `ChargeAttack.java`.

## 4-Gate Verification Evidence

1. **Gate-1 (Automated Non-Author Review — NOT independent human review):**
   - `vl-validator` (`a31533fc`) initially returned `REJECT` (1 blocking finding: `cod_w` interact reach `6.88 >= 6.0` blocks + missing `refresh_hand`/positive control in `edge_tax_aquatic_fish_puffer.rs`).
   - Fixed in `edge_tax_aquatic_fish_puffer.rs` (`tp @s 3.5 64.0 5.5` within 2.0–2.24 blocks, `refresh_hand`, `squid_ctl` positive control); `vl-validator` (`a31533fc`) re-audited and returned **`ACCEPT_WITH_RESIDUALS` (Blocking Set: EMPTY)**.
2. **Gate-2 (Live SmolMC Suite):**
   - `CARGO_TARGET_DIR="$PWD/target/vl-check" scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_aquatic_ -- --test-threads=4`: `0 passed; 13 failed; 13 ignored` (`0.83s`), `0` decode errors, uniform `MISSING` setup failure on `/summon`.
   - After `edge_tax_aquatic_fish_puffer.rs` reach fix: `edge_tax_aquatic_fish_puffer::` `0 passed; 3 failed; 3 ignored` (`0.29s`), uniform `MISSING` setup failure on `/summon`.
3. **Gate-3 (Live Unmodified Stock 26.3 Witnesses):**
   - `VL_REFERENCE_ROOT="$PWD" CARGO_TARGET_DIR="$PWD/target/vl-check" scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_aquatic_ -- --ignored --test-threads=1`: **`13 passed; 0 failed`** (`599.85s`, `0` decode errors).
   - After `edge_tax_aquatic_fish_puffer.rs` reach fix: `edge_tax_aquatic_fish_puffer::` `--ignored --test-threads=1`: **`3 passed; 0 failed`** (`159.88s`).
4. **Gate-4 (Throwaway Mutation Validation):**
   - Isolated APFS copy `${VL_WORK_DIR:-/tmp/vl-work}/mut-aquatic` (deleted after run): mutated `PUFFER_STING_GAME_EVENT` from `9` to `10` in `edge_tax_aquatic_support.rs`.
   - Target `pufferfish_sting_stock` **FAILED** (`TARGET_RC=101`, `17.52s`); companion `fish_flop_drown_variants_stock` **PASSED** (`COMPANION_RC=0`, `38.82s`).

## Defects on SmolMC

| ID | Class | Test(s) | Vanilla Expectation (`unz/`) | Observed on SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| `ENT-AQUA-01` | `MISSING` | All 13 `entities::edge_tax_aquatic_*` scenarios | Spawnable `turtle`, `squid`, `glow_squid`, `dolphin`, `pufferfish`, `cod`, `salmon`, `tropical_fish`, `nautilus`, `zombie_nautilus` | `/summon` replies `commands.summon.failed` (0 decode errors) | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_aquatic_ -- --test-threads=4` |

## Non-Blocking Residuals (Static Review Notes)

- In `edge_tax_aquatic_turtle.rs:69-77`, poking post-breed `egg_holder` covers `!hasEgg()` after breeding (which also sets `age = 6000`); summoning `{has_egg:1b,Age:0}` would isolate `Turtle.canFallInLove()` independently of age.
- `edge_tax_aquatic_support.rs` retains unused `IDX_POSE`, `POSE_SWIMMING`, and `IDX_EFFECT_PARTICLES` constants for aquatic taxonomy clarity, and `fill_pen`'s `y_int_top` branch (`66`).
