# entities::loot_xp_matrix — death loot & experience matrices

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::loot_xp_matrix::`.
All cases await independent contract approval. Latest run (2026-12-10, isolated
copy ENT-LOOT): 16 tests, **7 passed / 9 failed**, failure set identical across
three consecutive runs (run2/run3/run4 logs compared; stable).

Module: `crates/sessions/src/vanilla_likeness/entities/loot_xp_matrix.rs`
(`mod loot_xp_matrix;` added at entities/mod.rs line 9, copy only).

## Coverage

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Loot matrix (player kill) | `unz/data/minecraft/loot_table/entities/{cow,pig,sheep(+white),chicken,zombie,skeleton,creeper,spider,enderman}.json` | Per-species rows: cow leather 0..2 + beef ≥1; pig porkchop 1..3; sheep mutton 1..2 + white_wool =1; chicken raw chicken =1 + feather 0..2; zombie rotten_flesh 0..2 (+rare allowed); skeleton arrow/bone 0..2; creeper gunpowder 0..2 (creative, no-explode asserted); spider string 0..2 (+eye allowed); enderman pearl 0..1 |
| Gated-pool negatives | `zombie.json` pool 2 (`killed_by_player`+2.5%), `spider.json` pool 1 (`killed_by_player`, count uniform [-1..1]), `creeper.json` pool 1 (attacker `#minecraft:skeletons`) | Fall-death zombie: zero orbs + zero rare drops (blocked by missing mob fall damage); player-killed creeper: never a music disc (passes) |
| XP orb splitting | `Monster.java:34`, `ExperienceOrb.java:210-219,357-358`, `Entity.java:257-271` + `ExperienceOrb.java:33` (idx 8) | Zombie death orbs = {3,1} or {3,1,1} at metadata idx 8 (blocked: no orbs spawn — ENT-03) |
| Environmental zero-XP | `LivingEntity.java:1663-1668,480-481,1480-1497` | Fall-killed zombie drops zero experience_orb (blocked by missing fall damage) |
| Baby gates | `LivingEntity.java:588-594,1649-1660` | Baby cow drops no loot/XP (blocked: breeding unimplemented) |
| Equipment bonus XP | `Mob.java:346-368`, `EquipmentSlot.java:80-82`, `DropChances.java:15-17`, summon NBT `LivingEntity.java:788,856` + `EntityEquipment.java:14` + `ItemStack.java:108-114` | `/summon zombie {equipment:{mainhand:{id:"minecraft:iron_sword"}}}` rewards 6..8 XP (blocked: no orbs + summon ignores mob NBT) |

## Defects observed by this module

| ID | Class | Vanilla expectation and source | Observed | Test |
| --- | --- | --- | --- | --- |
| LXM-01 | MISSING | `MobKind::from_name` (crates/sessions/src/replication/mobs.rs:53-64) knows only cow/pig/sheep/zombie/skeleton/creeper; vanilla loot tables exist for chicken/spider/enderman and `SummonCommand` accepts any summonable type | `fixture_mob("chicken"/"spider"/"enderman")` panics `MISSING FUNCTIONALITY: cannot spawn mob X: InvalidRequest`; `/summon minecraft:spider` likewise fails (`commands.summon.failed`) | loot_matrix_chicken/spider/enderman rows, fall_killed_spider, player_killed_spiders_drop_spider_eye (5 tests) |
| LXM-02 | DISCREPANCY (ENT-02 class) | A zombie spawned at y=90 falls ~26 blocks and dies: `calculateFallDamage` = floor(dist+1e-6-3.0) ≥ 23 ≥ 20 HP (`LivingEntity.java:1962-1974`) | Zombie survives the fall unharmed, pursues and attacks the player for 150 ticks; no EntityEvent(3) | fall_killed_zombie_drops_no_player_gated_loot_or_experience |
| LXM-03 | MISSING | Wheat feeding emits `EntityEvent(18)` love hearts (`Animal.java:182-189`) and breeding spawns a baby with `DATA_BABY_ID` (index 16) = true; the baby then drops neither loot nor XP (`LivingEntity.java:588-594`) | No EntityEvent(18), no baby within 120 ticks; production replication code contains no love/breeding implementation (grep verified 2026-12-10) | baby_cow_killed_drops_no_loot_and_no_experience |
| LXM-04 | MISSING (ENT-03) | A killed zombie (xpReward=5, `Monster.java:34`) spawns experience_orb entities (`LivingEntity.dropExperience` 1663-1668 → `ExperienceOrb.awardWithDirection`), values {3,1} or {3,1,1} at metadata idx 8 | Zombie dies and drops loot but zero experience_orb AddEntity packets within 25 ticks | zombie_death_experience_orbs_follow_vanilla_greedy_split; summoned_zombie_with_iron_sword_drops_six_to_eight_xp |
| LXM-05 | MISSING | `/summon` with NBT loads entity tags: `LivingEntity.java:856` reads `"equipment"` via `EntityEquipment.CODEC` (slot-name → ItemStack{id,count}, `ItemStack.java:108-114`) | The summon command succeeds but SmolMC's handler (`commands/handlers.rs` `summon`) parses no mob NBT; equipment is silently dropped, so the equipped-zombie XP bonus (6..8) can never be observed | summoned_zombie_with_iron_sword_drops_six_to_eight_xp |

Passing rows double as positive evidence: cow/pig/sheep/zombie/skeleton/creeper
player-kill drops land inside the vanilla loot-table ranges, and a mutation probe
(min raised to 1 for rotten_flesh / arrow+bone / gunpowder in the isolated copy,
reverted afterwards) still passed — SmolMC really drops those items, so the
zero-min rows are not vacuous. The creative-mode creeper row also proves SmolMC
does not target or swell at an invulnerable (creative) player, matching
`Player.canBeSeenAsEnemy` (`Player.java:722-723`, `GameType.java:67-72`) and
`SwellGoal.canUse`'s non-null-target requirement.

## Authoring notes / traps found while tracing

- **26.3 attack charge scales melee damage.** `baseDamageScaleFactor() = 0.2 +
  scale²·0.8` (`Player.java:1168-1171`) with `scale = clamp((attackStrengthTicker+0.5)/delay,0,1)`
  (`Player.java:1801-1803`); the ticker increments per tick (`Player.java:267`),
  resets on item change (`Player.java:271-274`) and in `onAttack` (`Player.java:928,1815-1822`).
  A diamond sword (7.0 base = baseline 3.0 + DIAMOND bonus 3.0, `Items.java:1322`,
  `ToolMaterial.java:26,50-52`; delay 12.5 ticks) deals only 1.83904 on a swing at
  ticker 3 — observed exactly. Kill loops must charge ≥14 ticks after the sword
  fixture and space swings ≥13 ticks; otherwise first hits are weak, mobs survive
  longer than expected, knockback drift pushes them past the attack-range check
  (`Player.java:1990-1992`, buffer 3.0 at `ServerGamePacketListenerImpl.handleAttack:2091`)
  and later swings are silently rejected — this was the source of earlier
  run-to-run flakiness in cow/skeleton rows.
- **Creeper fuse confound.** A survival-mode creeper 2 m from the player primes
  immediately (`SwellGoal.canUse`: target within 3 blocks) and explodes at ~t32;
  block destruction then drops dirt (vanilla-legal under `mob_griefing` default
  true, `GameRules.java:56`), which would mask loot-table behaviour. The creeper
  rows therefore run in creative mode (mobs never target an invulnerable player)
  and additionally assert no `Explode` packet.
- **Orb split is not the brief's {3,1}.** `getExperienceValue(2) = 1`, so 5 XP
  splits 3+1+1; the third orb merges into the second only when a random id in
  [0,40) matches its id mod 40 (`tryMergeToExisting`/`canMerge`, p=1/40). Vanilla
  yields {3,1,1} typically or {3,1}; both are asserted (seed-independent per
  AUTHORING §3).

## Open questions

1. Charged-creeper head drops (`Creeper.killedEntity:175-186` →
   `charged_creeper/root.json` → per-type heads) are not covered: forcing a
   powered creeper's explosion to kill a specific mob deterministically was not
   feasible within budget.
2. `gameplay/fishing.json` (junk/treasure/fish weights 10/5/85, open-water
   treasure gate) was read but not tested: bite loot needs bobber-in-water plus
   bite RNG; existing fishing tests cover cast/retrieve only.
3. The zombie rare-drop pool's positive side (2.5% gate) is statistically
   unreachable in reasonable samples (~277 kills for 99.9%); its negative side
   is blocked by LXM-02. Until fall damage works, "no gated drops on environmental
   death" cannot be distinguished from "feature absent".
4. SmolMC rejected a sword swing when the skeleton drifted to ~5.5-6 m; vanilla's
   exact reach semantics (eye→AABB distance vs `maxReach + hitboxMargin + 3.0`,
   `AttackRange.java:96-107`) were not asserted here — combat-area territory.

## Harness gaps encountered

- `fixture_mob` supports only the six `MobKind` species; spider/chicken/enderman
  tests panic at setup (valid MISSING reports per AUTHORING §4, but their gate
  assertions never run).
- No way to spawn a baby mob directly: `/summon` ignores mob NBT (LXM-05) and
  breeding is unimplemented (LXM-03), so the baby loot/XP gates are unverifiable
  until one of those lands.
- `until()` panics with a generic message plus the last 25 events; precondition
  tests were restructured to `tick(n)` + explicit asserts so failure messages
  carry the vanilla citation (used in the two XP tests and both fall tests).
## STATUS (updated 2026-12-10)

Independent source-only validation (fresh non-author session; full report in
`scratchpad/entities/VALIDATION_ENT_BATCH.md`, key citations re-verified by
the coordinator in `unz/`): **16/16 source-accepted.** The 7 passes and 9
setup-masked failures match the table above and are stable across runs. The
module remains gated on the stock differential and mutation gates (no stock
witnesses are embedded in the file yet — queued as a follow-up task). All
cases stay **Awaiting validation** until those gates run.
