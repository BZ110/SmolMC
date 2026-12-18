# Entities edge slice `edge_tax_land_allay` — TYPE-AXIS LAND-ALLAY family: `mobInteract` GIVE (copyWithCount(1) into the allay main hand + consume(1)) + TAKE (held stack returned, hand emptied) + busy-hand NO-OP fall-through + the actor-EXCLUDED hand-off SOUND (ALLAY_ITEM_GIVEN 2.0/1.0) + jukebox DANCE flag (DATA_DANCING 16 start/stop) + AMETHYST DUPLICATE (twin AddEntity + EntityEvent 18 + actor-excluded chime + 6000t DATA_CAN_DUPLICATE-17 cooldown + give-fall-through ordering negative)

Slice: **edge_tax_land_allay** (entities E-family; entity-type-taxonomy
scout gap row "allay behavior" — no pre-existing BEHAVIORAL witness
(grep-verified 2026-12-16: no `*allay*` test file; data/attribute rows and a
listener-radius debug scenario exist — attr_base_rows.rs:335+,
edge_loot2_rows.rs:88, edge_natspawn_support.rs:268, edge_sync2_rows.rs:63,
edge_evt_rows.rs:437-467, world/edge_wres_dbg_events.rs:97-136 — different
surfaces, no assertion overlap). The allay is absent from `MobKind` and the
summon roster). Mode: EXPAND/TESTS-ONLY (no production, no shared-harness, no
existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-allay` (fresh rsync of main
HEAD `55f682f`; `unz` symlinked read-only; NOT refreshed over unrecovered
work). Staging: local staging directory in the copy (manifest
`staging/MANIFEST.txt`, sha256). All tests are **gate-1 validated — ACCEPT
(2026-12-16, automated non-author review; NOT independent human review);
integrated on main (`e118710`, local, NOT pushed)** (gate-1..4 executed
below). The 6 SmolMC reds are the uniform `commands.summon.failed` D1 setup
mask (allay
absent from `MobKind` + the summon roster), not weakened; the unit self-check
leg passes (pure local arithmetic).

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` BEFORE the armadillo block — `allay` < `armadillo`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_land_allay_support.rs`
  (constants + the wire-index/equipment/sound-exclusion/dance/duplicate/mask
  inventory; 1 pure unit test —
  `edge_tax_land_allay_support_self_check`: the two synched indices, the
  MAINHAND slot id, the cooldown constant)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_land_allay_interact.rs`
  (6 dual scenarios — G1 give, G2 take, G3 busy-hand no-op, G4 give-sound
  actor exclusion, D1 jukebox dance flag start/stop, D2 amethyst duplicate +
  cooldown + give-fall-through ordering negative)

`mod.rs` lines inserted (exact, rustfmt order):

```rust
mod edge_tax_land_allay_interact;
mod edge_tax_land_allay_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 6 scenarios
→ 6 SmolMC tests + 6 stock witnesses + 1 support unit test = **13 registered
tests**.

## Feasibility trace (re-verified from unz/, 2026-12-16)

### SmolMC summonability — SETUP MASK (uniform `commands.summon.failed`)

- `MobKind` = exactly 6 kinds (cow/pig/sheep/zombie/skeleton/creeper —
  `crates/sessions/src/replication/mobs.rs:43-50`); NO allay kind.
- `/summon` special roster (`crates/sessions/src/commands/handlers.rs:854-877`)
  = tnt/lightning_bolt/snowball/egg/ender_pearl/arrow ONLY; `allay` falls to
  `MobKind::from_name` → None → `commands.summon.failed`. EVERY allay summon
  replies `commands.summon.failed` → the shared `cmd`/`summon` helpers panic
  at the precondition (the documented MISSING FUNCTIONALITY setup-mask class,
  ENT-edge_tame2-01 family). Verified by running the slice (gate-2).

### Stock reachability (all server-side, unz/-cited)

| Mechanism | Source | Asserted here |
|---|---|---|
| GIVE: `copyWithCount(1)` → MAINHAND, `consume(1)`, ALLAY_ITEM_GIVEN, LIKED_PLAYER | `Allay.java:286-293,483-485` | G1 |
| TAKE: `setItemSlot(MAIN_HAND, EMPTY)`, ALLAY_ITEM_TAKEN, `player.addItem`, erase LIKED_PLAYER | `Allay.java:294-308` | G2 |
| Busy-hand no-op: duplicate/give/take gates all fail → `super.mobInteract` PASS | `Allay.java:280,286,294,309-310` | G3 |
| Hand-off sound EXCLUDES the actor (`playSound(player, this, …)`) | `Allay.java:291`; `Level.java:388-390`; `ServerLevel.java:1131-1141`; `PlayerList.broadcast` | G4 |
| Held-item wire = equipment, MAINHAND slot 0, emptied slot shipped per tick | `LivingEntity.java:3093-3103,3180-3193`; `EquipmentSlot.java:14`; `ServerEntity.java:354-371` (pairing) | G1-G3 |
| Synched indices DATA_DANCING 16 / DATA_CAN_DUPLICATE 17 (BOOLEAN) | `Allay.java:83-84,137-141`; Entity 0-7 + LivingEntity 8-14 (`LivingEntity.java:184-190,326-332`) + Mob 15 (`Mob.java:103,308-310`) + PathfinderMob defines none | support inventory |

## Witness list → unz citations

1. `allay_give_moves_one_item_into_hand` — G1 (Allay.java:286-293,483-485;
   LivingEntity.java:3093-3103,3180-3193; EquipmentSlot.java:14).
2. `allay_take_returns_item_and_empties_hand` — G2 (Allay.java:294-308;
   LivingEntity.java:3186 emptied-slot ship).
3. `allay_busy_hand_is_noop` — G3 (Allay.java:280,286,294,309-310).
4. `allay_give_sound_excludes_actor` — G4 (Allay.java:291; Level.java:388;
   ServerLevel.java:1131-1141; PlayerList.broadcast).
5. `allay_jukebox_dance_flag` — D1 (JukeboxBlock.java:67-76;
   JukeboxPlayable.java:37-65; JukeboxBlockEntity.java:121-133;
   JukeboxSongPlayer.java:56-83; GameEvent.java:48; Allay.java:109,314-325,
   380-384,83,139; ServerPlayerGameMode.java:432-437;
   JukeboxBlock.java:52-64; JukeboxBlockEntity.java:51-61).
6. `allay_duplicate_on_amethyst` — D2 (Allay.java:280-285,462-477,80,450-460,
   493-502; duplicates_allays.json; ServerLevel.java:1263-1265;
   Level.java:388; SoundEvent.java:40-42).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
|---|---|---|---|---|---|
| ENT-edge_tax_land_allay-01 | MISSING (setup mask) | all 6 SmolMC legs | `/summon minecraft:allay` → `commands.summon.success` (SummonCommand; EntityTypes.ALLAY) | SmolMC replies `commands.summon.failed` (MobKind has no allay — replication/mobs.rs:43-50; handlers.rs:854-877) | `edge_tax_land_allay --test-threads=2` on the copy's test binary |

## Gate results

### Gate-1 compile (2026-12-16, copy)

`cargo test -p smolmc-sessions --features vanilla-likeness --no-run` rc=0;
the ONLY warning in the build is pre-existing (`edge_raid_bottle.rs:362`
unused variable — NOT a slice file). Zero warnings from the two slice files.
Test binary:
`target/vanilla-likeness-opt/debug/build/smolmc-sessions/2f1ed1cb0604b28d/out/smolmc_sessions-2f1ed1cb0604b28d`.

### Gate-2 SmolMC filter run (2026-12-16, log `staging/gate2_smolmc.log`)

`edge_tax_land_allay --test-threads=2` → **1 passed / 6 failed / 6 ignored**,
rc=101. The 1 pass is the support self-check; all 6 scenario legs (G1-G4,
D1-D2) fail at the FIRST `/summon minecraft:allay` with the uniform
`commands.summon.failed` SETUP mask (ENT-edge_tax_land_allay-01 — the
predicted D1 mask class, verified by the feasibility trace). No assertion
ever executed on SmolMC.

### Gate-3 stock witnesses (log `staging/gate3_stock.log`)

**Final (2026-12-16, `--ignored --test-threads=1`): 6/6 PASS, rc=0.**
Every witness green against unmodified vanilla 26.3 (VL_REFERENCE_ROOT = the
main checkout `.tools/mc-26.3`; native JDK 25). Intermediates — both root
causes were MY OWN test-derivation bugs, fixed in the SLICE files (no
expectation weakened):

1. **Run 1 (tier-1, 58.11 s): 3/4** — busy_hand read the held equipment from
   the since-mark window; a no-op ships NO new equipment row (the held-item
   row predates the mark). Fixed to read the FULL history (`equip_now`), the
   correct contract check for "still holds exactly 1".
2. **Run 2 (tier-1+2, 91.61 s): 5/6** — D2's AddEntity predicate expected
   `>= 2` allay rows since the mark, but the ORIGINAL was summoned before
   the mark, so only the TWIN's row (1) arrives in the window (the dump
   proved the duplicate itself ran: index-17 false row + consumed amethyst
   at t24). Fixed to "a twin id != s.id appeared".

### Gate-4 mutation (expected-constant form — the only executable form)

Form label: **expected-constant**. An implementation mutation is NOT
executable here: SmolMC production has no allay path (the SmolMC legs are
setup masks before any contract row), and the stock backend runs UNMODIFIED
vanilla 26.3 (jar). The mutations target the tests' own expected constants
(`staging/MUTATION.md`):

- **M1** (tier-1): give expected equipment count `("emerald", 1)` →
  `("emerald", 2)` (the "gives the whole stack" wrong behavior). Result:
  **KILLED** — failed at the INTENDED assertion (interact.rs:90 on the final
  bytes, `left: ("emerald", 1)` actual vs `right: ("emerald", 2)` mutant;
  re-run pinned to final bytes — `staging/mutation_rerun.log`), rc=101
  (`staging/mutation_run.log` on the tier-1 bytes).
- **M2** (tier-2): chime volume `2.0` → `1.0` in the duplicate scenario's
  sound expectation (the call-site literals at `Allay.java:283` are 2.0/1.0).
  Result: **KILLED** — failed at the shared `assert_one_sound_exact`
  (`edge_tax_equine_support.rs:481`, expected 1/1 got 2/1 = the mutant);
  the mutant touched ONLY the allay D2 call site (shared support file
  untouched) — see `staging/MUTATION.md`, `staging/mutation2_run.log`.
- Revert + hash verify: reverted files sha256 == baseline
  (`staging/MANIFEST.txt`, REVERT_VERIFIED, `diff` clean).

## Not yet covered (source-backed exclusions / remaining rows)

- **Delivery loop (T2, AllayAi)**: `GoToWantedItem`/`GoAndGiveItemsToTarget`
  (`AllayAi.java:74-77`) need flight pathfinding + a matching dropped item +
  a liked player + the 60-t pickup cooldown (`ITEM_PICKUP_COOLDOWN_DURATION`)
  + RNG throw pitch (`THROW_SOUND_PITCHES`, 0.9 chance at `gameTime%7==0`,
  `:169-173`) — not deterministically observable in a bounded window;
  excluded rather than guessed.
- **Cooldown EXPIRY (6000 t)**: only the bounded NEGATIVE (every index-17
  row false within the window) is asserted; the per-tick decrement
  (`Allay.java:450-455`) flips the boolean only at 0 — a 6000-tick wait is
  outside any reasonable window.
- **Spawn-cap null path** (`EntityType.create` → `:465` null-check):
  unreachable with two allays — excluded source-backed.
- **LIKED_PLAYER** (`Allay.java:292`): brain memory, no direct wire surface;
  observable only indirectly (hurtServer immunity `:149-151`, delivery target).
- **Ambient/hurt/death sounds** (`Allay.java:175-187`): RNG cadence
  (`Mob.baseTick:327` `nextInt(1000) < ambientSoundTime++`; a fresh allay's
  counter starts 0 → no ambient before any hurt reset — `Mob.java:335-343`).
- **Dance client-side rows**: `isSpinning`/animation ticks (`Allay.tick
  :233-247`) are client-only (no unz client package); the panic-stop path
  (`aiStep:214-217`) needs damage.
- **`removeWhenFarAway` = false** (`Allay.java:425-427`): no-distance despawn
  negative — not observed quickly in-slice.
