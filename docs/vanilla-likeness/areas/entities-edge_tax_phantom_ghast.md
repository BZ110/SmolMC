# PHANTOM + GHAST edge-tax slice (`edge_tax_phgh`)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_tax_phgh_*.rs`
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_tax_phgh`
Status of every test: **awaiting independent validation**.
Isolated copy: `/tmp/vl-work/ent-phgh` @ base `7813029` (registration in the COPY's
`entities/mod.rs` only; main checkout untouched).

## Setup mask (ruling 1 — CONFIRMED, uniform)

`ENT-edge_phantom_ghast-01`: SmolMC has NO phantom/ghast surface — the `MobKind`
roster (32 kinds, `replication/mobs.rs:44-146`) contains neither family, so
`/summon phantom|ghast` replies `commands.summon.failed` (the `from_name→None`
refusal, `commands/handlers.rs:1321`/`:1445-1446`); `/summon fireball` IS
live (`commands/handlers.rs:1272` → `Summoned::Fireball` →
`replication/entities.rs:229` → `pvp::ENTITY_FIREBALL=53`; validator F1
fold) but is a BARE entity — no ghast owner/charging/deflection context,
no row reduces to it; the control API refuses too (`spawn_mob_inner → InvalidRequest`,
`lib.rs:1542-1545`). Every scenario therefore runs as a stock-only witness and
the SmolMC-side `dual!` test carries the uniform mask panic
(`require_phgh_surface`, `edge_tax_phgh_support.rs:113-127`) — 9 reds expected,
all with the identical mask token.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Ghast charge cadence + charging flag | `world/entity/monster/Ghast.java:438-506` (1015@chargeTime 10 = T+9; 1016+fireball@20 = T+19; `chargeTime=-40` → re-fire +60; `setCharging(chargeTime > 10)` :504; dirty-only-on-change `SynchedEntityData.java:62-75`) | `phgh_state_ghast_charge_cadence` (+ probe `phgh_probe_ghast_cadence`) | two full cycles: Δ(warn→fire)=+10 exact, Δ(fire→fire)=+60 exact, data 0, idx-16 `Bool` [(warn+1,true),(fire,false)]×2, fireball owner == ghast, spawn 4 blocks ahead at the eye band, idx-9 flat 10.0 |
| Ghast no-target negative | `Ghast.java:448-450` (canUse: target != null; acquisition \|dy\| ≤ 4 `:65-67`) | `phgh_state_ghast_no_target_negative` | \|dy\| = 16.5 pinned: zero 1015/1016/fireball in 200 ticks; positive trigger = idx-9 pairs |
| Phantom size-NBT variants + clamp | `SummonCommand.java:46` (NBT overload → `finalize=false` → `finalizeSpawn` `Phantom.java:150-154` skipped); clamp [0,64] `:88-90`; pairing + dirty resend | `phgh_state_phantom_size_variants` (+ probe `phgh_probe_size_nbt_q1`) | size −5 → ZERO idx-16 rows (clamp 0 == default → no dirty); 10 → [Int(10), Int(10)] one tick; 100 → [Int(64), Int(64)] |
| Ghast fireball impact + explosion | `hurtingprojectile/LargeFireball.java:33-57` (onHitEntity 6.0F `fireball(fb,owner)`; onHit → explode power 1, MOB interaction); `Projectile.java:303-304` fall-through; `ServerLevel.java:1288-1290` (MOB + mobGriefing false → KEEP, fire=false) | `phgh_combat_ghast_fireball_player_hit` | DamageEvent(player, `minecraft:fireball`, direct=fb); Cb::Explode radius 1.0, blocks >= 1 (the count is sampled positions — `ServerExplosion.java:269-287` returns `toBlow.size()` regardless of interaction, so it is NOT proof of KEEP; the mob_griefing-false KEEP law is source-traced); min health <= 34.0 = 40 − 6.0 (max_health pinned 40; the 6.0 impact landed; a blast < 6.0 is cooldown-swallowed, `LivingEntity.java:1294-1300`) |
| Reflected kill (Q2) | `Player.java:994-1003` → `ProjectileDeflection.java:24-31` AIM_DEFLECT; owner flip `Projectile.java:312-319`; `Ghast.java:105-112` hurtServer(1000.0F); loot `unz/data/minecraft/loot_table/entities/ghast.json` pool idx 2 (direct fireball + #is_projectile + killed_by_player → music_disc_tears ×1) | `phgh_combat_ghast_reflected_kill` (+ probe `phgh_probe_reflected_kill_timing`) | punch-the-fireball mid-flight → ghast RemoveEntity + disc ×1; ordering fb < disc; the disc IS the owner-flip mechanism proof |
| Phantom burn repair (P3) | `Mob.java:508-510/:540-568` (isSunBurnTick: monsters_burn ∧ br>0.5 ∧ rand·30<(br−0.4)·2 ∧ !water/powder ∧ canSeeSky → ignite 8.0s); `EnvironmentAttributes.java:65` default FALSE; timeline `day.json:90` keyframes | `phgh_combat_phantom_burn_daylight` (+ probe `phgh_probe_phantom_burn_feasibility`) | noon (time 6000), open sky: FLAG_ONFIRE bit0 idx-0 + `minecraft:on_fire` DamageEvent; 200-tick window (P(no burn) ≈ 3e-4) |
| Phantom swoop strike | `Phantom.java:313/:327-337/:411-423` (scan `reducedTickDelay(20)`=10, sweep `adjustedTickDelay(10)`=5, PHANTOM_SWOOP vol 10.0 pitch [0.95,1.05) :334, doHurtTarget :419 → `Mob.java:1494-1497` + `LivingEntity.java:4394-4396` mob_attack; 1039 `LevelEvent.java:39`); damage 6+size | `phgh_combat_phantom_swoop_strike` | size-2 phantom: swoop sound (vol 10.0, pitch band, source HOSTILE 5), DamageEvent(player, mob_attack, direct=phantom), 1039 within 4 blocks data 0, min health == 12.0 (20 − 8.0; ONE strike lands in the 220-window and regen only raises, so the MIN is the regen-resistant strike floor; NORMAL difficulty is the identity on `scalesWithDifficulty`, `Player.hurtServer :689-700` — EASY measured 8.0 → 5.0) |
| Creative targeting negative | `Phantom.java:376-381` (isCreative guard) + `TargetingConditions.java:12/:24-26` DEFAULT=forCombat → canBeSeenAsEnemy rejects creative | `phgh_combat_phantom_swoop_creative_negative` | 100 ticks (two scan cycles): zero swoop/1039/damage; positive trigger = idx-9 pairs |
| Cat fear interaction | `Phantom.java:387-401/:407-408` (scan bbox+16 every 20+ ticks → cat.hiss() → isScaredOfCat → goal stops); `Cat.java:270-272` hiss; CLASSIC default `Cat.java:205-212` (NBT summon skips the randomizing `finalizeSpawn` :410-415); volume 1.0 `LivingEntity.java:2453-2455`; adult pitch (0.8,1.2) getVoicePitch; source NEUTRAL 6 | `phgh_combat_phantom_cat_fear` | hiss is POSITION-based `Cb::Sound` (no entity id) — attributed by proximity to the cat's summon point (the wire pos is fixed-point ×8, `ClientboundSoundPacket.java:27-29`, band 5.0); ≥1 swoop sound NECESSARILY precedes the hiss (the cat scan lives in `PhantomSweepAttackGoal.canContinueToUse` — SWOOP phase only); ZERO 1039/damage (fear suppresses the strike before intersection); hiss volume 1.0, pitch (0.8,1.2), source NEUTRAL 6 |

Probe lineage (bat R1 precedent): `edge_tax_phgh_probe.rs` ships the four
empirical gates as strict subsets of the law rows — P1 (size-NBT Q1), P2+P4
(cadence off-by-one + index), P3 (burn feasibility), P5 (deflection timing).
All four ran GREEN on stock 26.3 (round 3: `test result: ok. 4 passed`,
`witnesses/probe-round3.log`).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| (none new) | — | — | — | — | — |

Known broken contract carried by this slice: `mobs_deep.rs::phantom_burns_in_daylight`
(:1622-1652) calls `fixture_mob("phantom")` — no SmolMC surface (mask above) —
so it can never pass as written. Its vanilla contract (noon phantom ignites,
FLAG_ONFIRE bit0 + on_fire damage) is now carried by
`phgh_combat_phantom_burn_daylight` (stock-witnessed, P3-gated). `mobs_deep.rs`
is an existing test contract — untouched per the authoring rules.

## D-ledger findings

- **P3 (MONSTERS_BURN timeline resolution)**: the flat reference world
  resolves `gameplay/monsters_burn` TRUE at noon — probe P3 measured the burn
  live (idx-0 bit0 + on_fire DamageEvent). The `EnvironmentAttributes.java:65`
  default FALSE is overridden by the timeline `day.json:90` keyframes
  (false@12542 / true@23460, modifier "or"). The burn row ships.
- **P5 (deflection timing)**: the punch-the-fireball empirical window is
  green — the reflected kill lands within the 200-punch-tick loop with the
  disc drop. The row ships at full strength.
- **Cadence off-by-one (P4)**: the derived T+9/T+19/+60 arithmetic confirmed
  exactly (start tick T first-increments — `GoalSelector.java:124-130` start +
  `tickRunningGoals(true)` in one pass). No re-derivation needed.
- **Q1 (size-NBT ordering)**: `{size:10b}` survives (NBT summon →
  `finalize=false` → `finalizeSpawn` skipped); `{size:-5b}` emits ZERO idx-16
  rows (clamp to default → no dirty). Confirmed empirically AND from source.
- **Cat sound-variant determinism**: the NBT summon skips the randomizing
  `finalizeSpawn` (`Cat.java:410-415`), so the define-time CLASSIC default
  (`Cat.java:205-212`) is deterministic without an NBT pin — documented in
  the row, no fixture NBT needed.

## Not yet covered (investigated or known, no test)

- **GHAST ambient volume 5.0** (`Ghast.java:145-147`): EXCLUDED — the ambient
  roll `nextInt(1000) < ambientSoundTime++` (`Mob.java:327`, field default 0
  `:128`, reset −80 `:341-343`) has no deterministic first-fire bound
  (P(first fire ≤ N) < 1 for every N) — the B9 mechanism; a bounded window
  carries an unbounded flake tail.
- **Phantom flap audio/particles**: client-only — `tick()` guards on
  `level().isClientSide()` (`Phantom.java:117`); no server packet path.
- **Phantom anchor trajectory**: the anchor point is an unsynched private
  field (`Phantom.java:52`) with 3-way RNG re-rolls (`:459-474`) — assert
  event cadence, never path.
- **Natural-spawn rules** both families (`PhantomSpawner.java` /
  `Ghast.checkGhastSpawnRules` `:149-156`): no command path.
- **HappyGhast**: separate family (leash-covered `edge_leash_physics.rs`).
- **EntityEvent codes**: neither family emits any (grep: zero `entityEvent`
  calls in Phantom.java/Ghast.java).
- **Phantom flight goal budget**: the circle/float phase audio-free laws are
  covered indirectly by the swoop scene's geometry; a dedicated flight row was
  dropped for budget (the swoop row's acquisition + cadence carry the chain).

## Negative / mutation validation evidence

Gate 4 (≥ 4 mutations, throwaway copy) — see
`.agent-state/agent/runs/phgh-gates/REPORT.txt` for the final mutation log.

## Harness issues and requests

**Residual env flake (validator F3 fold)**: the ghast charge-cadence rows
carry a ~17% environmental flake on stock (`@e[type=minecraft:ghast,limit=1]`
intermittently misses a living ghast; plain keep_ghast ~40%, tolerant
skip-on-miss ~17% — ghast random-walk + selector miss). Failure mode is
LOUD (precondition red, `left:1 right:2` at probe.rs/state.rs asserts),
never a silent pass; retry protocol = ONE exact re-run (both independent
shard hits re-ran green). D-law candidate; if a recurrence appears, reopen
with a decode_errors-aware dump before any tolerance change (trio F3/R2
precedent). The native probe/shard tools reject the copy's executable-mode delta
(`scripts/vanilla_likeness/test_agent_harness.py`); the documented shell
pattern (`scripts/vanilla_likeness/test.sh` + `VL_REFERENCE_ROOT`) was used
for all stock runs, logs under
`.agent-state/agent/runs/phgh-gates/witnesses/`.
