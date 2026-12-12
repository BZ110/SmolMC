# Entities edge slice `edge_raid` — RAID FAMILY (omen chain, boss bar, waves, bottle, persistence)

Module: `crates/sessions/src/vanilla_likeness/entities/` (files `edge_raid_support.rs`,
`edge_raid_omen.rs`, `edge_raid_bottle.rs`, `edge_raid_bossbar.rs`, `edge_raid_waves.rs`,
`edge_raid_persist.rs`)
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_raid`
Status of every test: **gate-1 validated — ACCEPT_WITH_RESIDUALS blocking EMPTY, fix round, INTEGRATED in `d9ef2b3` (automated review, 2026-12-12)**; see STATUS below.

Coverage-ledger slot: Tier 2 #1 (G4 raid family), interactions M108–M121.

## Scope and dedup (verified by reading the covering files)

This slice owns the raid FAMILY beyond what existing tests cover:

- `world::edge_wres_misc_raids` owns the `raids` gamerule + the basic ADD field set
  (name/progress/color/overlay/flags) + rule-toggle REMOVE. NOT duplicated here;
  the omen-file scenarios start from the same stock-proven village fixture but
  assert the CONVERSION contract (amplifier pass-through, 600-tick duration,
  flags 14, same-tick add-before-remove) and the gate branches (outside village,
  peaceful, max omen level, sub-max re-conversion, no-position expiry).
- `survival::effects` (`add_packet_*`) owns the `/effect give` packet fields for
  all 38 effects (flags 14, old-style harness). NOT duplicated; the bottle file
  owns the ITEM chain (component → drink → BAD_OMEN 120000 flags 12 → dispose
  sound → stack consumption).
- `edge_loot2` owns the bottle LOOT data (`set_ominous_bottle_amplifier` uniform
  [0,4], pillager-captain pool). NOT duplicated; the bottle file owns the
  component VALUE → effect AMPLIFIER pass-through (rows 0..=4 + default).
- `edge_spawn_despawn` owns despawn. The peaceful scenario's discards are the
  `notInPeaceful` type-flag path (`Mob.checkDespawn`), not distance despawn.
- This slice owns: the Bad Omen → Raid Omen conversion fields and gates, the
  300-tick countdown progress matrix (f32 bit-exact), the wave machine
  (difficulty-dependent composition tables, bonus rolls, leader/banner,
  equipment pairing), join-by-summoned-raider progress arithmetic, the
  victory/defeat/peaceful terminal chains, HERO OF THE VILLAGE, and the
  restart persistence surface (raid codec + raider uuid re-join + bar
  re-ADD with progress 1.0).

## The mechanism (source inventory)

The full citation map lives in the module doc of `edge_raid_support.rs`
(every expectation below traces to a `unz/net/minecraft/**` path + line +
branch). Summary:

1. **Omen chain**: `BadOmenMobEffect.applyEffectTick` (village ∧ ¬peaceful ∧
   non-spectator ∧ (no raid ∨ level < 5)) → `MobEffectInstance(RAID_OMEN, 600,
   amp)` (3-arg ctor → visible=true, showIcon=true → ADD flags 14) +
   `setRaidOmenPosition` + Bad Omen ends. `RaidOmenMobEffect` ticks only at
   duration 1; position ≠ null → `createOrExtendRaid` + bar; position null →
   silent expiry. `Raid.absorbRaidOmen`: level += amp+1, clamp [0,5].
2. **Bottle**: `OminousBottleAmplifier` (intRange 0..4, `EFFECT_DURATION`
   120000) → `onConsume` → BAD_OMEN (6-arg ctor false/false/true → flags 12);
   `Consumables.defaultDrink` 32 ticks; completion order (EntityEvent 9 →
   GENERIC_DRINK vol 0.5 pitch [0.9,1.0) at player pos → effect →
   OMINOUS_BOTTLE_DISPOSE vol/pitch 1.0 at block pos → `stack.consume(1)`
   survival-only).
3. **Boss bar**: ADD at raid tick 1 (cooldown 300 → `updatePlayers`), name
   `event.minecraft.raid`, progress 0.0, color RED 2, overlay NOTCHED_10 2,
   flags 0; countdown progress k/300 (f32 bit-exact) at raid tick k; wave 1
   ON raid tick 300 = ADD_tick+299 (the countdown branch does not return, so
   the spawn loop fires the same tick the cooldown hits 0); inter-wave reset
   at the first raid tick after the last death (cooldown 300 + base name +
   return); next wave at (last-death tick)+301; `raiders_remaining` composite
   name at `ticksActive % 20 == 0` with alive ≤ 2 (top-level translate stays
   `event.minecraft.raid`; the count rides in `extra`).
4. **Waves**: tables `Raid.java:887` (VIND {0,0,2,0,1,4,2,5}, EVO
   {0,0,0,0,0,1,1,2}, PIL {0,4,3,3,4,4,4,2}, WIT {0,0,0,0,3,0,0,1}, RAV
   {0,0,0,1,0,1,0,2}; bonus waves index `numGroups`); bonus rolls
   (:797-830: VIND/PIL easy/normal {0,1}, hard {0,1,2}; WITCH easy∥w≤2∥w==4 →
   0; RAV !easy∧bonus → {0,1}); `numGroups` FIXED at construction (EASY 3,
   HARD 7 — difficulty must precede the omen); leader = first
   `canBeLeader()` in spawn order (`RaiderType.VALUES`: VINDICATOR, EVOKER,
   PILLAGER, WITCH, RAVAGER — :887; EVENT spawns exempt the random 6%);
   HEAD banner = the `white_banner` item (`getOminousBannerTemplate`
   :702-704 — `Items.BANNER.white()`) carrying the 4-component ominous
   patch (`getBannerComponentPatch` :689-700 — 8-pattern `BANNER_PATTERNS`,
   `tooltip_display` hiding it, `item_name`, `rarity` UNCOMMON), drop
   chance 2.0; weapons: pillager crossbow (`finalizeSpawn`), vindicator
   iron axe (`applyRaidBuffs`; the default-slot axe is skipped when a raid
   is set); equipment rides the tracking-start pairing bundle (spawn tick).
5. **Join**: `Raider.aiStep` at `gameTime % 20 == 0` + `Raids.canJoinRaid` →
   `joinRaid(groupsSpawned, exists=true)` → `addWaveMob(updateHealth=true)` →
   `totalHealth += 24` → `updateBossbar`. `Raider.hurtServer` refreshes the
   bar BEFORE the damage lands — a damage burst leaves the bar one hit stale,
   so the join packet is the first to reflect the new denominator:
   (23N+24)/(24N+24) f32 bit-exact.
6. **Terminals**: peaceful → `stop()` → REMOVE on the first stepped tick +
   `notInPeaceful` discards (all five raid kinds, `EntityTypes.java`);
   village loss (bed HEAD destroyed — the HOME POI is HEAD-only,
   `PoiTypes.java:45-50,108`; POI removal deferred via `getServer().execute`,
   `ServerLevel.java:1569-1594`) → LOSS → defeat.full at celebration tick 20
   → REMOVE at tick 600 (name→REMOVE = 580 exactly); victory (amp-2 omen →
   level 3 → `hasBonusWave` → EASY 3+1 waves) → `postRaidTicks` 40 → VICTORY
   + HERO OF THE VILLAGE (48000, amp level−1, flags 12) at F4+41 → victory.full
   at F4+61 → REMOVE at F4+641.
7. **Persistence**: `Raids` SavedData ("raids") + `Raid.MAP_CODEC` + raider
   `Wave/CanJoinRaid/RaidId` (re-join `addWaveMob(updateHealth=false)`);
   POI records persist WITH ticket state (`PoiManager extends SectionStorage`,
   `PoiRecord.pack` carries `freeTickets`) so the village survives; the
   reloaded raid's bar is a NEW `ServerBossEvent` (private ctor — `Mth
   .createInsecureUUID`, `Raid.java:152-167`) whose progress is the `BossEvent`
   ctor default **1.0F** (`BossEvent.java:20-26`; the private ctor never calls
   `setProgress`); the reload-time `addWaveMob(updateHealth=false)` runs
   `updateBossbar` per raider read (:770) at health/totalHealth = 1.0 — equal,
   silent → re-ADD carries progress 1.0 with a NEW bar UUID. A freshly
   constructed raid would show 0.0 (public ctor :146 `setProgress(0.0F)`).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Bad Omen conversion fields + same-tick order | `world/effect/BadOmenMobEffect.java:21-31`; `world/effect/MobEffectInstance.java:53-59,203-221`; `network/protocol/game/ClientboundUpdateMobEffectPacket.java` | `edge_raid_omen::bad_omen_in_village_converts_to_raid_omen_preserving_amplifier` | amp 0 row: (0, 600, flags 14), one removal, update ≤ removal tick |
| Conversion village gate | `BadOmenMobEffect.java:23` (`level.isVillage`); `server/level/ServerLevel.java:1600-1610`; `ai/village/poi/PoiManager.java:190-203` | `..._outside_village_never_converts_but_converts_on_return` | negative (60-tick window at 100 blocks) + positive sibling on return |
| Conversion peaceful gate | `BadOmenMobEffect.java:23` | `..._on_peaceful_never_converts_but_converts_after_difficulty_reset` | negative + positive after `difficulty normal` |
| Omen position gate | `world/effect/RaidOmenMobEffect.java:15-35` | `raid_omen_expiring_without_omen_position_starts_no_raid` | expiry removal observed; zero bar packets ≤ 60 ticks after |
| Max omen level gate | `BadOmenMobEffect.java:26`; `raid/Raid.java:251-253,263-278` | `bad_omen_at_max_raid_omen_level_does_not_convert` | amp-4 conversion (4, 600, 14); level-5 raid blocks re-conversion |
| Sub-max re-conversion | same | `bad_omen_below_max_raid_omen_level_converts_again` | amp-2 conversion (2, 600, 14); second conversion (0, 600, 14) |
| Bottle amp matrix | `world/item/component/OminousBottleAmplifier.java`; `Items.java:1968` | `edge_raid_bottle::ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4` | rows 0..=4: (amp, 120000, flags 12), completion order, slot empty (survival) |
| Bottle default component | `Items.java:1968` | `..._without_component_has_amplifier_zero` | bare item → amp 0 |
| Bottle use-gated | `world/item/component/Consumable.java:59-77` | `undrunk_ominous_bottle_applies_no_bad_omen_until_drunk` | negative idle window + positive drink sibling |
| Countdown matrix | `raid/Raid.java:326-345,141-150`; `server/level/ServerBossEvent.java` | `edge_raid_bossbar::raid_boss_bar_counts_down_one_progress_packet_per_tick` | ONE ADD (0.0/RED 2/NOTCHED_10 2/flags 0) + 300 UPDATE_PROGRESS k/300 f32 bit-exact + zero other ops through wave-1 tick |
| Wave-1 spawn tick + horn | `Raid.java:552-616,530-550,658-660`; `ClientboundSoundPacket.java` | same countdown test | wave 1 ON ADD_tick+299; EASY composition [4,6]; one RAID_HORN (NEUTRAL 6, 64.0, 1.0, 13 blocks ±0.2, y = player y) |
| Alive-count name | `Raid.java:352-360`; `network/chat/ComponentSerialization.java:70-86` | `edge_raid_bossbar::raid_boss_bar_reports_remaining_raiders` | composite name shape (top-level key + `extra` int); exactly one (equality-suppressed repeats); inter-wave reset chain (0.0 at F, base name at F+1, 1/300 at F+2); all raiders really removed |
| Peaceful stop | `Raid.java:291-294,280-284`; `entity/EntityTypes.java:218,291,303,339,343` (`.notInPeaceful()`); `entity/Mob.java:754-757` | `edge_raid_bossbar::raid_stops_and_illagers_are_discarded_on_peaceful` | REMOVE at first stepped tick; discards ≤ 20 ticks; no post-stop traffic |
| Village loss | `Raid.java:304-315,428-444`; `ai/village/poi/PoiTypes.java:45-50,108`; `ServerLevel.java:1569-1594` | `edge_raid_bossbar::raid_bar_reports_defeat_when_the_village_is_destroyed` | defeat.full in [F+20, F+24] (execute-queue deferral disclosed); no progress packets on the loss path; REMOVE at name+580 exactly |
| HARD wave-1 composition | `Raid.java:797-830,885-897` | `edge_raid_waves::hard_wave_1_widens_the_bonus_roll` | VIND [0,2], PIL [4,6], total [4,8]; no EVO/WIT/RAV; difficulty before omen (numGroups fixed at construction) |
| Leader + banner + equipment | `Raid.java:574-578,775-779,689-704,887`; `monster/PatrollingMonster.java:62-75`; `monster/illager/Pillager.java:157-159`; `monster/illager/Vindicator.java:135-140,167-179`; `server/level/ServerEntity.java:331-371` | `edge_raid_waves::wave_leader_carries_the_ominous_banner` | exactly one slot-5 `white_banner` carrying all four patch component IDs (banner_patterns, tooltip_display, item_name, rarity — values wire-verified, see Open questions 1) on vind-if-any-else-pil (leader = first `canBeLeader()` in `RaiderType.VALUES` spawn order, :887); weapons per kind at slot 0; no other head items |
| Join arithmetic | `raid/Raider.java:89-117,285-291,294-297`; `raid/Raid.java:618-635,743-773`; `raid/Raids.java:112-114` | `edge_raid_waves::summoned_raider_joins_the_active_raid_progress` | damage burst leaves bar one hit stale (N−1 packets, disclosed values); summoner AddEntity; exactly one join packet (23N+24)/(24N+24) f32 bit-exact; silent window burst→join |
| Victory chain + HOTV | `Raid.java:399-425,428-444,473-475,263-278`; `raid/Raider.java:125-146` | `edge_raid_waves::victory_after_bonus_wave_grants_hero_of_the_village` | EASY wave rows 1-4 (incl. bonus wave from amp-2 level 3); cadence F_n+301 per wave; VICTORY at F4+41 (HOTV amp 2, 48000, flags 12); victory.full at F4+61; REMOVE at F4+641 |
| Restart persistence | `raid/Raids.java:35-45`; `raid/Raid.java:73-98,152-167`; `raid/Raider.java:200-238`; `ai/village/poi/PoiManager.java:44-52`; `ai/village/poi/PoiRecord.java:31` | `edge_raid_persist::raid_persists_across_restart_with_progress_one` | re-ADD ≤ 60 ticks: NEW bar UUID, progress exactly 1.0, RED/NOTCHED_10/flags 0; identical raider uuid set + kinds; villager reload; stable window (no REMOVE/progress) |

18 dual scenarios = 18 SmolMC tests + 18 ignored stock witnesses (36 test
functions). Every scenario is one function run identically on both backends
(`dual!` from `edge_phys_support`; the persist file declares an area-local
`dual_rst!` twin of the world slice's restart macro — registered in this copy
only).

## Defects

SmolMC has NO raid production code (investigation: `raid` mentions only in
`effects.rs` state names, `gamerules.rs:113` `Raids = b("raids", true)`,
`commands/scoreboard.rs:331-332` stat names nothing increments,
`commands/registries.rs:383,423-424` item/effect lists,
`protocol-777/src/components.rs:111` + `item_catalog.rs:407` the amplifier
component name; boss-bar encoders exist in `protocol-777/src/ui.rs` but are
driven ONLY by the explicit `/bossbar` command; `replication/mobs.rs:43-63`
roster = cow/pig/sheep/zombie/skeleton/creeper; `commands/handlers.rs:854-933`
summon roster excludes villagers/illagers; item use = buckets/armor only
(`replication/combat.rs` `Action::Use`); no POI/village system).

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_raid-01 | SETUP (uniform fixture mask) | 14 village-based scenarios | villager summon succeeds (`/summon` + villager MobKind; `BadOmenMobEffect.java:23` needs `isVillage`) | `commands.summon.failed` (no villager in the summon roster, `commands/handlers.rs:854-933`) | `raid_smolmc_shard4.log` |
| ENT-edge_raid-02 | MISSING (consumable use) | bottle amp-matrix (amp-0 row) + default-component | UseItem → 32-tick drink → EntityEvent 9 + BAD_OMEN chain (`Consumable.onConsume`) | no server traffic for UseItem within 40 ticks (item use = buckets/armor only, `replication/combat.rs`) | `raid_smolmc_shard4.log` |
| ENT-edge_raid-03 | MISSING (component sync) | bottle undrunk-then-drunk (amp-2 row) | the given `ominous_bottle_amplifier=2` component syncs to the client slot | synced stack carries NO amplifier component (even non-default) | `raid_smolmc_shard4.log` — LINE-REF NOTE: shard4 cites `edge_raid_bottle.rs:150`; that is the shard4-era byte. The FINAL delivery bytes carry the identical panic message at `:158` (verified against the staged manifest hash `f6c34c61`); do not mismatch `:150` against the final bytes. The definitive final-bytes SmolMC shard run closes at integration (the gate-2 driver produces the definitive surface). |
| ENT-edge_raid-04 | INVESTIGATE/DISCREPANCY (root cause ESTABLISHED 2026-12-12) | bottle stock witnesses — completion latency | source-exact use duration 32 ticks: `startUsingItem` sets `useItemRemaining = getUseDuration` (`LivingEntity.java:3746` → `ItemStack.java:769-771` → `Item.java:346-350` → `Consumable.consumeTicks` :92-94 = (int)(1.6×20) = 32 ← `Consumables.java:36-38`/`:18`, `Items.java:1571`/`:1968`); the witness window must therefore see the completion ~32 game ticks after the use-start flag | the RUNNING server completes the use in **4-5 game ticks** (repro: flag-ON→event9 t69→t74, t70→t75, t130→t134 — 3/3 across 2 runs; full non-truncating dumps, `fmt_events` harness `mod.rs:1851-1857`; logs `raid_stock_bottle.log`, `raid_probe_potion.log`). ROOT CAUSE (probe steps b/c, revision 13): SYSTEMIC, not bottle-specific — `minecraft:potion` (same `DEFAULT_DRINK` class) completes in 4 ticks. Mechanism: the frozen server loop keeps ticking PLAYERS at 20 Hz real time (`TickRateManager.isEntityFrozen` :72-74 excludes players; `ServerLevel.tick` entity loop :413-436 is not `runs`-gated; `tickTime()` :366-368 IS), so `useItemRemaining` decrements every loop iteration while game-time stamps advance only on `tick step` iterations. jar==unz==RUNNING verified: `reference_server.py:135` launches `.tools/mc-26.3/versions/26.3/26.3.jar` — the jar the coordinator's step-(a) javap diff matched to unz. The witness's ANCHORED design (completion tick observed, never asserted; 40-tick window) is VALIDATED by this finding — no contract change; the stale "send-tick + 32/33" rationale comment at `edge_raid_bottle.rs:178-181` is reported for a comment-only follow-up (not applied — slice bytes untouched this round). | `raid_probe_potion.log`, `raid_stock_bottle.log`, revision 13 |
| ENT-edge_raid-05 | INVESTIGATE/DISCREPANCY (open sub-question) | bottle stock witnesses — `entity.generic.drink` strict negative | the drink sound (`entity.generic.drink`, registry 701) is delivered: `Consumable.emitParticlesAndSounds` :118 `user.playSound(GENERIC_DRINK, 0.5, pitch)` is UNCONDITIONAL (`hasConsumeParticles` gates only particles, :104-106); delivery certain from source — `isSilent` false (`Entity.java:1618-1620` DATA_SILENT; `setSilent` callers: NBT-load :2358 + `ConversionType.java:158` only), `Level.playSound` :364-394 gate-free, `ServerLevel.playSeededSound` :1127 broadcasts at range `getRange(0.5)`=16.0 (`SoundEvent.java:40-42`) with the player at distance 0 (`PlayerList.broadcast` :670-685) — and the SAME pipeline delivered 1910 (`MobEffect.java:104`) + 1194 (`PlaySoundConsumeEffect.java:28`) in the SAME tick | the RUNNING server sent ZERO `entity.generic.drink` packets 3/3 (+ the probe). REFINEMENT (revision 13): under the established mechanism the use ran its full 32 decrements, so `remaining` passed 24/20/16/12/8/4 → 6 mid-use emission opportunities (`shouldEmitParticlesAndSounds` :121-127, waitTicks = (int)(32×0.21875) = 7) + 1 at completion (`onConsume` :62) = 7 attempts — ALL missing. The completion-time miss CANNOT be timing-explained (it fires at any duration). The divergence is confined to the running server's `Entity.playSound`/GENERIC_DRINK path (open question 5). GOVERNANCE: the strict negative is an INTERIM differential bar pending root cause; unz remains the contract of record; a harness capture artifact would make the strict negative a FALSE contract. The parity-bar ruling is the SUITE OWNER's at integration — coordinator ruling: interim bar accepted pending root cause, this row is the tracking mechanism. | `raid_stock_bottle.log`, `raid_probe_potion.log`, open question 5 |

Exact first-failure strings per test: see "SmolMC shard results" below.
The omen-expiry scenario is GREEN on SmolMC (genuine; see revisions).
ENT-edge_raid-04/05 are STOCK-side divergences (the SmolMC bottle rows fail
earlier, at the consumable-use/component-sync masks above); both are tracked
here pending the suite owner's integration ruling.

## Traps found while tracing

1. **Wave cadence off-by-one**: the countdown branch of `Raid.tick` does NOT
   return — a wave spawns ON the tick its cooldown hits 0 (wave 1 =
   ADD_tick+299, not +300; inter-wave = last-death+301, not +302). Derived
   from `Raid.java:326-350` (countdown/reset branches) + `:377-397` (the
   spawn loop runs in the SAME tick after the fall-through; the reset branch
   :345-348 is the only one that returns).
2. **`hurtServer` refreshes BEFORE the damage** (`Raider.java:285-291`): a
   damage burst leaves the bar one hit stale — the join observable is the
   first packet reflecting the new denominator, and the burst's last packet
   is (23N+1)/(24N), not (23N)/(24N).
3. **Composite boss-bar names**: `raiders_remaining` is a MutableComponent
   with siblings — the wire keeps the top-level `translate` key
   `event.minecraft.raid` and carries the count in `extra`
   (`ComponentSerialization.java:70-86`). Asserting the top-level key alone
   would conflate it with the base name; asserting `with` at the top level
   would miss the count entirely.
4. **`/kill` is a full damage path**: `LivingEntity.kill` (:319-322) →
   `hurtServer(genericKill, MAX_VALUE)` → `die()` at command time → raid
   state updated immediately; the `RemoveEntities` broadcast comes 20 ticks
   later (`LivingEntity.tickDeath` :579-586 counts deathTime; synchronous
   untrack via `PersistentEntitySectionManager.onRemove`). Killing via
   `/damage <uuid> 100 by @s` gives the PLAYER killer credit
   (`Raider.die:137-139`) without melee mechanics.
5. **Effect flags depend on the constructor arity**: the Bad Omen conversion
   uses the 3-arg ctor (visible=true, showIcon=true → flags 14); the bottle
   and HOTV use the 6-arg `(false, false, true)` (flags 12); `/effect give`
   uses the 5-arg with particles=true (flags 14 — the survival area's
   contract). An off-by-one-arity mistake silently changes the asserted
   flags byte.
6. **`numGroups` is fixed at Raid construction** (`Raid.java:835-856`): the
   HARD scenario must set the difficulty BEFORE the omen is absorbed, else
   the raid is EASY-shaped (3 groups) and the wave-1 bonus roll uses the
   easy range.
7. **POI occupancy persists WITH tickets** (`PoiManager extends
   SectionStorage`; `PoiRecord.pack` carries `freeTickets`;
   `SerializableChunkData.read:193-214` re-validates against blocks): the
   village survives restart, so the reloaded raid does NOT go to LOSS. Had
   tickets been memory-only, the first post-restart raid tick would evaluate
   `!isVillage(center)` → LOSS (groupsSpawned > 0) and the persistence
   contract would be untestable mid-wave.
8. **The reloaded raid's bar shows progress 1.0**: the private ctor
   (:152-167) skips the public ctor's `setProgress(0.0F)` (:146), so the
   `BossEvent` default 1.0F survives until `updateBossbar` changes it — and
   with undamaged raiders it never changes (1.0 == 1.0, equality-suppressed
   broadcast). A restart that silently re-created the raid would show 0.0 +
   a fresh 300-tick countdown — the 1.0 assert is the discriminator.
9. **Frozen-stock command timing**: console/chat commands run between ticks
   (`LivingEntity.kill`, `setblock`, `difficulty`, `/damage` all apply at
   command time); packets they trigger are stamped with the CURRENT frozen
   tick. The cadence anchors in this slice observe those stamps
   (UPDATE_PROGRESS(0.0) at the burst tick) instead of guessing.
10. **Bundle delimiters**: 26.3 sends bundle members as separate packets
    wrapped in `BUNDLE_DELIMITER` (id 0x00) — the harness decodes unknown ids
    as `Cb::Other` (no decode error), so AddEntity/Equipment pairs arrive as
    independent events stamped with the same tick.

## Open questions and uncertainties

1. **Banner pattern contents**: RESOLVED by wire verification (mutation-copy
   evidence, `raid_mut_leader.log` tick 375, with the proposed harness
   codecs): the decoded slot-5 patch on the leader (pillager id 3) is a
   `white_banner` (item 1417) carrying exactly the four components of
   `getBannerComponentPatch` :689-700 — `BannerPatterns` with the 8
   (pattern, dye) pairs IN SOURCE ORDER: (#23 rhombus_middle, cyan 9),
   (#31 stripe_bottom, light_gray 8), (#32 stripe_center, gray 7),
   (#1 border, light_gray 8), (#36 stripe_middle, black 15),
   (#17 half_horizontal, light_gray 8), (#3 circle_middle, light_gray 8),
   (#1 border, black 15); `TooltipDisplay { hide_tooltip: false,
   hidden_components: [74] }` (= `DEFAULT.withHidden(BANNER_PATTERNS,
   true)`, :694); `item_name` = translate `block.minecraft.ominous_banner`
   (:695 + :105); `Rarity(1)` = UNCOMMON (:697 + `Rarity.java:14`). The
   in-test assertion stays at component-ID PRESENCE + item identity because
   value-level matching needs the proposed harness codec variants (which do
   not exist in the unpatched shared harness the test must also compile
   against — see Harness issues); if the codec patch lands, the assertions
   can be strengthened to these exact values.
2. **SmolMC bed `setblock` state parsing**: RESOLVED by shard1 — SmolMC accepts
   `minecraft:white_bed[facing=south,part=foot]` (the persist test's
   `setblock` replies `commands.setblock.success[3, 64, 3]` /
   `...[3, 64, 4]`); the fixture's red surfaces at the NEXT step (the villager
   summon, below).
3. **`raid_omen` expiry removal on SmolMC**: shard1 observed SmolMC granting
   `raid_omen` (duration 20 ticks, flags 14) and NOT removing it within the
   (buggy) 10-tick window — the scenario was red with a precondition mask, not
   green-but-vacuous. After the window fix (revision 2), the shard2 result
   decides whether SmolMC's effect system expires it at all.
4. **Stat/trigger packets on victory** (`awardStat(RAID_WIN)` +
   `CriteriaTriggers.RAID_WIN.trigger`): not asserted (stat-sync surface is
   outside this slice; the HOTV effect packet is the observable contract).
 5. **Why the running server delivers no `entity.generic.drink` packet**
    (ENT-edge_raid-05 sub-question, OPEN): the 7-attempt derivation
    (revision 13 — 6 mid-use + 1 completion) is source-certain and the
    completion attempt is timing-independent, yet zero 701 packets arrive
    while 1910/1194 — same `ServerLevel.playSeededSound` :1117-1128
    pipeline, same tick, same player, distance 0 — do. The residual
    difference between the paths is confined to `Entity.playSound`
    :1604-1609 (isSilent gate — false for players) and the GENERIC_DRINK
    event/volume(0.5)/pitch(0.9-1.0) values; no source gate explains the
    miss. Candidates left for the root-cause follow-up: a capture-layer
    artifact specific to the event/volume/pitch triple (which would make
    the strict negative a false contract — the governance note in
    ENT-edge_raid-05), or a running-server divergence inside the sound
    broadcast for that event. Until ruled, the strict negative stands as
    the INTERIM differential bar and unz remains the contract of record.

## Not covered (with reasons)

- **`/raid` command**: NOT COVERABLE on either backend —
  `server/commands/Commands.java:283-285` registers `RaidCommand` only under
  `SharedConstants.DEBUG_DEV_COMMANDS || IS_RUNNING_IN_IDE` (both off on a
  dedicated server; `SharedConstants.java:103`). Precedent:
  `world-edge_waudit.md:320`.
- **RAID_TIMEOUT 48000 ticks** (`Raid.java:103,317-320`): a 40-minute stock
  witness — cost exclusion.
- **Chunk-unload pause** (`Raid.java:289-302`: `active = hasChunkAt(center)`
  + `setVisible`): unload control × raider-removal interaction — separate
  slice territory (chunk loading), excluded here.
- **Ravager riders** (`Raid.java:581-599`: group 5 → pillager riders,
  groups ≥ 7 → evoker/vindicator riders): require NORMAL/HARD full runs
  (~25-35 min each) — cost exclusion; the rider join path shares the
  witnessed `joinRaid`/`addWaveMob` arithmetic.
- **6-failed-spawn-attempts → stop** (`Raid.java:394-397`): hard to force on
  a flat world with a reachable village.
- **Enchant odds** (`Raid.getEnchantOdds:858-862` + the weapon enchant
  providers): single RNG draws with no every-seed invariant — bounded
  windows only; the weapons themselves (unenchanted item identity) ARE
  asserted.
- **Multi-omen absorption chain**: one full raid cycle per omen; the clamp
  formula (level += amp+1, [0,5]) is cited in the omen scenarios' docs and
  witnessed at the boundaries (amp 4 → level 5 blocks; amp 2 → level 3
  re-converts + bonus wave).
- **Celebration sounds / `IS_CELEBRATING`** (`Raider.celebrate`): RNG-bound
  + data-index fragility; the bar-side celebration (names/REMOVE) is fully
  asserted.
- **Raider despawn resistance** (`Raider.removeWhenFarAway:267-269` — false
  while in a raid): `edge_spawn_despawn` owns despawn; cited here only.
- **amp > 4 `/give` validation**: the item-component codec is the
  world/commands boundary; the loot-side clamp is `edge_loot2`'s contract.
- **numGroups NORMAL/HARD wave COUNTS** (5/7 full runs): cost exclusion;
  EASY = 3 (+ bonus from level > 1) is witnessed via the victory chain.
- **Victory HERO_OF_THE_VILLAGE for non-player heroes** (e.g. iron golems —
  `Raid.tick:407-420` iterates `heroesOfTheVillage`): the player row is
  witnessed; the LivingEntity branch shares the same loop.
- **Spectator + omen-position expiry** (omen expiry under spectator:
  `RaidOmenMobEffect.applyEffectTick` :22-33 skips the create+clear branch
  when `mob.isSpectator()` (:24), and `Raids.createOrExtendRaid` :116-119
  early-returns null for a spectator — the position is kept for a later
  non-spectator expiry): reachable only via a mid-omen gamemode switch
  (the fixture starts in survival); the non-spectator expiry paths (with
  position, and the no-position negative) are witnessed.
- **Village re-centering** (`Raid.java:305-307` — `!isVillage(center)` →
  `moveRaidCenterToNearbyVillageSection`, :450-457: nearest village section
  within `SectionPos.cube(center, 2)`): needs a second village fixture;
  excluded (single-village fixture only).
- **Horn `playSound` far-player branch** (`Raid.java:545` — the RAID_HORN
  reaches a player only when `distBtwn <= 64.0 || playersInRaid.contains(player)`;
  `playersInRaid` = the bar's players, :533): the far-OUTSIDE-the-set branch
  needs a second, distant client — cost exclusion; the witnessed horn is the
  local-player row (13-block interpolation, :542-543).
- **`updateRaiders` membership-cleanup paths** (`Raid.java:485-528` —
  removal from the raid set when the raider is removed/wrong-dimension/
  beyond `RAID_REMOVAL_THRESHOLD_SQR` (12544 = 112²), or after
  `tickCount > 600` when the entity is absent from the level, or when
  outside-village `noActionTime > 2400` accumulates `ticksOutsideRaid >= 30`):
  despawn-adjacent; ownership boundary with `edge_spawn_despawn` (which owns
  despawn contracts); cited here only.

Count: 16 entries (the 12 original + the 4 gate-1 validator micro-branches
added 2026-12-12; an earlier delivery message's "17" was a miscount — the
doc list is operative).

## Negative / mutation validation evidence

**19/19 mutants KILLED** (round of 2026-12-12 09:23-10:59; summary
`raid_mut_round_summary.txt`, per-mutant logs `raid_mut_<tag>.log`).
Discipline: throwaway copy (the mutation copy); each mutant is a
WRONG EXPECTATION VALUE applied to the slice's expectation (never a
compile/setup change); the EXACT stock witness runs under a NO-TEST-MATCH
`--list` guard (all 19 logs: "guard: 1 test(s) match the filter");
full-path filters; restore + `cmp` + `touch` after every mutant (post-round
slice integrity re-verified — 7/7 cmp-OK); distinct append-only logs;
abort-on-INVALID. A kill requires the mutant-specific assertion failure
carrying the REAL observed value — never a compile error, setup panic or
timeout.

| # | mutant | wrong expectation | witness (stock, full path) | kill evidence |
|---|--------|-------------------|----------------------------|---------------|
| m01 | omen-duration | conversion ADD row dur 600→599 | `edge_raid_omen::stock_bad_omen_in_village_converts_to_raid_omen_preserving_amplifier` | `left: (0, 600, 14)` |
| m02 | omen-flags | CME-repair UPDATE row flags 6→14 | same | `left: (0, 600, 6)` |
| m03 | omen-amp4 | amp-4 ADD row (4,600,14)→(5,600,14) | `edge_raid_omen::stock_bad_omen_at_max_raid_omen_level_does_not_convert` | `left: (4, 600, 14)` |
| m04 | omen-peaceful | peaceful gate inverted (multi-line anchor) | `edge_raid_omen::stock_bad_omen_on_peaceful_never_converts_but_converts_after_difficulty_reset` | `converted on PEACEFUL` |
| m05 | bottle-duration | effect dur 120000→1200 | `edge_raid_bottle::stock_ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4` | `duration 120000 != 1200` |
| m06 | bottle-default-amp | default component amp 0→1 | `edge_raid_bottle::stock_ominous_bottle_without_component_has_amplifier_zero` | `amplifier 0 != 1` |
| m07 | bottle-order | completion order arm inverted | `edge_raid_bottle::stock_ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4` | `completion order` |
| m08 | countdown-denom | progress denom 300→299 | `edge_raid_bossbar::stock_raid_boss_bar_counts_down_one_progress_packet_per_tick` | `k/300 f32 bit-exact` |
| m09 | wave-tick | wave-1 tick +299→+300 | same | `: 0 raiders` |
| m10 | horn-volume | RAID_HORN volume 64.0→1.0 | same | `left: 64.0` |
| m11 | reset-cadence | inter-wave reset tick +1 | `edge_raid_bossbar::stock_raid_boss_bar_reports_remaining_raiders` | `inter-wave reset` |
| m12 | peaceful-timing | peaceful REMOVE timing (multi-line anchor) | `edge_raid_bossbar::stock_raid_stops_and_illagers_are_discarded_on_peaceful` | `REMOVE lands` |
| m13 | defeat-interval | defeat REMOVE +580→+579 | `edge_raid_bossbar::stock_raid_bar_reports_defeat_when_the_village_is_destroyed` | `REMOVE at defeat-name+580` |
| m14 | hard-leak | HARD composition leak check inverted | `edge_raid_waves::stock_hard_wave_1_widens_the_bonus_roll` | `evoker/witch/ravager AddEntities` |
| m15 | leader-slot | banner slot 5→4 | `edge_raid_waves::stock_wave_leader_carries_the_ominous_banner` | `found 0` |
| m16 | join-stale | burst row staleness formula inverted | `edge_raid_waves::stock_summoned_raider_joins_the_active_raid_progress` | `damage-burst progress row` |
| m17 | hotv-amp | HOTV amplifier 2→3 | `edge_raid_waves::stock_victory_after_bonus_wave_grants_hero_of_the_village` | `HOTV row` |
| m18 | victory-cadence | wave cadence +301→+302 | same | `cadence law` |
| m19 | persist-progress | re-ADD progress 1.0→0.0 | `edge_raid_persist::stock_raid_persists_across_restart_with_progress_one` | `re-ADD progress 1.0` |

Round notes: (1) the first attempt aborted at m01 with INVALID (flip) — a
DRIVER bug (the table's relpaths were bare file names while the flip code
joins the copy root + relpath; `FileNotFoundError` before any write) —
fixed to full repo-relative paths; the INVALID log was archived as
`raid_mut_m01-omen-duration.invalid-flip.log` and m01 re-run fresh (no
verdict contamination — the INVALID was a driver error, not a slice
verdict). (2) The wave-1 witnesses (m08-m19) ran under the PROPOSED harness
codec patch (applied in the throwaway copy only): without it the
`SET_EQUIPMENT` packets carrying the banner patch fail to decode and the
witnesses cannot observe the equipment at all — their kills would then be
caused by the codec gap, not the mutant (false kills). The shared-harness
bytes were restored after the round (cmp-verified; the patch remains a
PROPOSAL — `staging/edge_raid_harness_item_component_codecs.patch`).
Anchor-count summary (gate-1 bookkeeping): the 19 anchors are **15
single-line + 4 multi-line `@file` anchors** (m01-omen-duration,
m02-omen-flags, m04-omen-peaceful, m12-peaceful-timing — the `mut_anchors/`
old/new file pairs; an earlier delivery message's "10 single-line" was
stale). The operative guarantee is the driver-enforced uniqueness check
(every anchor verified unique against the current authoring bytes before
the flip; all 19 flips applied exactly once — 19/19 FLIP-OK).

## Stock witness results

Run #1 (`raid_stock_runs.sh`, 2026-12-12, log `raid_stock_omen.log`): the
omen batch FAILED at the first batch (exit 101; the runner stops on the
first red): **2 passed** (peaceful gate, no-position expiry — both genuine
greens), **4 failed** — all four on slice expectation bugs found and fixed
before any rerun: the two-row conversion contract (revision 7: in-village,
at-max PRECONDITION, below-max PRECONDITION) and the `move_player` account
name (revision 8: outside-village, which halted at the harness ENV assert).
The remaining 9 batches had not run yet.

Run #2 (07:01, post-revision-7/8): the omen batch went **GREEN (exit 0)**
— all 6 witnesses — and the suite reached the bottle batch
(`raid_stock_bottle.log`): **0 passed, 3 failed**, all on the shared
`assert_completion` cluster — revision 9 (the absent
`entity.generic.drink` sound = documented observed-vs-source divergence,
now a strict negative; the dispose position = block + 0.5 per axis; the
order chain without the drink slot; the soundOnAdded row added). The effect
row (amp/duration 120000/flags 12/completion tick) passed as derived. The
suite stopped at the bottle batch.

Run #3 (post-revision-9, the delivery run): omen GREEN (07:25-07:30) and
bottle GREEN (07:30-07:34) on the authoring copy; the countdown batch then
FAILED on the shared-harness codec gap (revision: Harness issues — the
countdown test's OWN assertions passed before the audit fired). The suite
stopped there.

Authoring-copy stock status after run #3: omen 6/6 green, bottle 3/3 green;
the 9 long batches are BLOCKED by the harness gap (all spawn wave 1; the
`SET_EQUIPMENT` packets carry the `tooltip_display`/`rarity` components of
the ominous-banner patch).

Mutation-copy verification (proposed codec patch applied there ONLY; slice
bytes CMP-identical to the authoring copy): countdown GREEN
(`raid_mutcopy_verify2.log`, exit 0 — after `raid_mutcopy_verify.log`
exposed the second gap component `rarity`), remaining GREEN
(`raid_mut_remaining.log`), peaceful GREEN (`raid_mut_peaceful.log`),
defeat GREEN (`raid_mut_defeat.log`), hard GREEN (`raid_mut_hard.log`),
leader GREEN after revision 10 (`raid_mut_leader_r2.log`; the first run
`raid_mut_leader.log` exposed the white_banner identity), join GREEN after
revision 11 (`raid_mut_join_r2.log`; the first run `raid_mut_join.log`
exposed the countdown-collision count window), victory GREEN after revision
12 (`raid_mut_victory_r2.log`; the first run `raid_mut_victory.log` exposed
the malformed `/damage ... by @s` SETUP), persist GREEN
(`raid_mut_persist.log`).

**All 18 stock witnesses validated**: omen ×6 + bottle ×3 on the authoring
copy (run #3), the 9 long/exact-tick witnesses on the mutation copy under
the proposed codec patch. These runs prove the codec patch unblocks every
wave-1 witness AND that the slice's derived expectations hold under it; the
authoring-copy suite re-runs unchanged once the patch is accepted.

## SmolMC shard results

Definitive shard: `raid_smolmc_shard4` (2026-12-12, current slice bytes;
`--test-threads=4`, log `raid_smolmc_shard4.log` in the evidence area,
cargo exit 101 = expected reds):
**1 passed, 17 failed, 18 ignored** (36 tests; 15112 filtered out; 3.32s).

| Mask class | Count | Tests | First failure (exact) |
| --- | --- | --- | --- |
| GREEN | 1 | `edge_raid_omen::raid_omen_expiring_without_omen_position_starts_no_raid` | — (the raid_omen removal arrives ~20 ticks like vanilla; zero boss packets for the following 60) |
| SETUP (uniform fixture mask) | 14 | all village-based scenarios (omen ×5, bossbar ×4, waves ×4, persist ×1) | `SETUP /summon minecraft:villager 5.5 64 4.5: vanilla replies commands.summon.success, got commands.summon.failed` at `edge_drops_support.rs:193` (`left: None`, `right: Some("commands.summon.success")` — the failure reply arrives wrapped, see revision 6; the summon roster has no villager: `commands/handlers.rs:854-933`) |
| MISSING (consumable use) | 2 | `edge_raid_bottle::ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4` (amp-0 row), `..._without_component_has_amplifier_zero` | `PRECONDITION: the bottle drink completes (amp 0 / default component) not reached within 40 ticks (stock=false)` at `edge_spawn_support.rs:203` — the UseItem packet produces NO server traffic (event dump: only BlockChangedAck/SetTime); item use = buckets/armor only (`replication/combat.rs`) |
| MISSING (component sync) | 1 | `edge_raid_bottle::undrunk_ominous_bottle_applies_no_bad_omen_until_drunk` | `PRECONDITION: the synced amplifier component must be 2, got None` at `edge_raid_bottle.rs:150` — SmolMC syncs NO `ominous_bottle_amplifier` component (even non-default; `protocol-777/src/item_catalog.rs:407` knows the name but the give path drops it) |

Superseded earlier shards: shard1 (`raid_smolmc_shard1.log`) — the bottle
masks were slice bugs (player-name + window; revisions 1-2). shard2/shard3 —
intermediate. The omen-expiry GREEN is stable across shard2/3/4.

Note: the waves.rs comment-only fix ("1-second (20-tick) Raid Omen") landed
during shard4's build window; comment-only diffs carry no behavior, and the
subsequent runs (stock witnesses) compile the final bytes.

## Slice revisions (found during authoring and the first stock batch)

1. **Bottle player-name bug** (shard1 observation): the three bottle scenarios
   passed the scenario label (`"Bottle1"`/`"Bottle2"`/`"Bottle3"`) as the
   `/clear` + `/give` target name. The harness player is `OP = "SpawnOp"`
   (`edge_spawn_support.rs:43`; the loot2 precedent passes `OP` —
   `edge_loot2_scenarios.rs:132`). On stock the same commands would reply
   `argument.entity.notfound.player` — a slice bug, NOT a missing
   functionality. Fixed to `OP` at all three `give_bottle` call sites; shard1's
   bottle mask (`/clear Bottle1` → `argument.entity.notfound.player`,
   `edge_drops_support.rs:447`) is therefore superseded by the shard2 result.
2. **Raid Omen expiry window bug** (shard1 observation): the no-position
   scenario granted `effect give @s minecraft:raid_omen 1 0` — 1 SECOND = 20
   ticks (`MobEffectInstance` counts down every tick via
   `LivingEntity.tickEffects` :868-890; `RaidOmenMobEffect` ticks only at
   `remainingDuration == 1`, `RaidOmenMobEffect.java:15-17`; null position →
   `applyEffectTick` true → duration 0 → removal at ~step tick 20) — but waited
   only 10 ticks for the removal. The stock witness would have failed too.
   Window widened to 30 and the doc/message wording corrected ("1-second"
   effect, duration-1 expiry tick). The support helper's "shortens to one tick"
   comment was corrected to "one second (20 ticks)" likewise.
3. **Join arithmetic re-verified against source after the fixes**: the summon
   position [10.5, 64, 10.5] is within `getRaidAt`'s 96-block radius
   (`ServerLevel.java:1620-1622` → `getNearbyRaid(pos, 9216)`); the summoned
   pillager's max health is exactly 24.0 (`Pillager.java:86`
   `MAX_HEALTH 24.0D`; attributes are per-class, spawn-reason-independent), so
   `joinRaid → addWaveMob(updateHealth=true) → totalHealth += 24.0 →
   updateBossbar` (`Raid.java:766-770`) produces exactly
   `(23N+24)/(24N+24)` — the asserted f32 expression (all terms integer-valued
   and exactly representable, so the single IEEE division is bit-equal to
   vanilla's accumulated sum).
4. **Component-sync sanitization discovery** (shard2 observation): the bottle
   amp matrix failed its amp-0 slot check with `the synced amplifier component
   must be 0, got None` — SmolMC synced NO component. Source trace: the wire
   encodes `components.asPatch()` (`ItemStack.java:158-166`) — the
   patch-vs-prototype delta only (`PatchedDataComponentMap.asPatch`
   :240-247) — and an entry EQUAL to the item's registered default is STRIPPED
   from the patch (`isPatchSanitized` :45-66 — `value.equals(defaultValue)` →
   unsanitized path → `set` :82-83 removes it). The default component is
   `OminousBottleAmplifier(0)` (`Items.java:1968`), so an explicit
   `[ominous_bottle_amplifier=0]` give syncs as an ABSENT component on ANY
   backend — SmolMC's `None` matches vanilla. The `give_bottle` slot check was
   a slice expectation bug: it now accepts absent-or-0 for amp 0 (the amp-0
   contract is the effect packet) and still REQUIRES non-default amps 1..=4
   to ride the wire.
5. **Omen-expiry scenario turned GREEN on SmolMC** (shard2/shard3): after the
   window fix (revision 2), `raid_omen_expiring_without_omen_position_starts_no_raid`
   passes on SmolMC — its effect system expires `raid_omen` at ~20 ticks like
   vanilla, and the scenario's two assertions (removal present; ZERO boss
   packets for 60 ticks after) both hold. This is a genuine green (not
   vacuous: the removal is a positive-evidence assertion), but it witnesses
   only the SmolMC side — the stock witness carries the vanilla contract.
6. **Failure replies arrive WRAPPED — `cmd_flex`** (shard3 observation): the
   bottle scenarios expected `commands.effect.clear.specific.failed` through
   the shared `cmd` helper (top-level `translate_key` equality) and got
   `left: None` — SmolMC DID reply, but `CommandSourceStack.sendFailure`
   wraps the message as `Component.empty().append(message).withStyle(RED)`
   (SmolMC mirrors vanilla exactly — `commands/source.rs:198-202`), so the
   key rides in `extra[]` and the top-level `translate_key()` is None; the
   flattened `plain()` text is the key (harness `plain()` walks translate +
   extra, codec.rs:343-374). No existing slice matches a FAILURE key through
   `cmd` (verified by grep) — this slice is the first, so the discovery is
   new. Fix: a slice-local `cmd_flex` in `edge_raid_bottle.rs` implementing
   the established `key_matches` contract (world/
   edge_social_support.rs:61-67): top-level translate == key, OR plain == key,
   OR plain starts with `key[`. Success-key sites keep the shared `cmd`
   (success replies deliver unwrapped — `commands/source.rs:170-195`).
   Corroborating evidence: SmolMC's admin-log line ("command source=") exists
   only for successes (source.rs:181-194) — the shard3 log shows no line for
   the failed effect-clear.

 7. **The conversion emits TWO UpdateMobEffect rows — the CME contract**
    (stock-run observation, `raid_stock_omen.log` batch 1, 2026-12-12: 4 of 6
    omen witnesses failed on the single-update expectation). The stock packet
    sequence at conversion is ADD(raid_omen, flags 14, dur 600) →
    UPDATE(raid_omen, flags 6, dur 600) → REMOVE(bad_omen), and the mechanism
    is now source- and JVM-verified:
    - `BadOmenMobEffect.applyEffectTick` :27 calls
      `addEffect(new MobEffectInstance(RAID_OMEN, 600, amplification))` while
      `LivingEntity.tickEffects` (:873) is iterating
      `activeEffects.keySet()`; `LivingEntity.addEffect` :1068-1070 PUTS
      raid_omen into that same map mid-iteration and fires
      `onEffectAdded` → `ServerPlayer.onEffectAdded` :1851-1853 sends the ADD
      with blend=true → flags 14.
    - applyEffectTick returns false (:29) → `tickServer` :211 returns false →
      `tickEffects` :883-885 calls `iterator.remove()` — which THROWS
      ConcurrentModificationException (the JDK map's key iterator checks the
      modification count on `remove()`; verified experimentally on the
      reference JVM 25: one-entry HashMap → next() → put() → remove() → CME)
      → swallowed by the `catch` at :891-892. Bad Omen therefore SURVIVES
      tick T and NO RemoveMobEffect is sent at T.
    - At tick T+1 both effects iterate; raid_omen is visited first (stable
      registry bucket order); `RaidOmenMobEffect
      .shouldApplyEffectTickThisTick` = `remainingDuration == 1` (:16-18) is
      false at 600, so `tickServer` only ticks the duration down to 599
      (:214-219 else branch). Bad Omen then runs its SECOND conversion:
      `addEffect` finds the existing 599 instance →
      `MobEffectInstance.update` :125-128 (`isShorterDurationThan` →
      duration = 600, changed = true) → `onEffectUpdated` →
      `ServerPlayer.onEffectUpdated` :1862-1866 sends the UPDATE with blend
      hard-coded false → flags 2|4 = 6, duration refreshed to 600.
    - applyEffectTick returns false again → `tickServer` false → this time
      `iterator.remove()` succeeds (no earlier structural modification in the
      pass) → `onEffectsRemoved` → `ServerPlayer.onEffectsRemoved`
      :1869-1878 sends RemoveMobEffect(bad_omen).
    Fixed to the exact two-row contract at all four assertion sites
    (`edge_raid_omen.rs`: in-village conversion, at-max PRECONDITION,
    below-max PRECONDITION, below-max second conversion); doc comments
    rewritten accordingly (scenario + `edge_raid_support` module header and
    `bad_omen_converts` helper). Determinism evidence: the UPDATE row appeared
    in 3/3 conversions across independent reference-server processes (amps
    0/2/4, game times 79/81/84). A flipped T+1 visit order would make
    `update()` compare 600 vs 600 → changed = false → no UPDATE row; the
    registry bootstrap is fixed, so the order is stable (noted in the
    scenario LIMITS). The world-slice precedent (`edge_wres_misc_raids.rs:104`)
    asserts membership only — this slice is the first to pin the row count,
    so the discovery was new. Mutation impact: m01/m02 re-anchored (their old
    anchors lived in the replaced failure-vector block) to multi-line
    tuple+message anchors, uniqueness verified; kill-greps now carry the
    observed row (`left: (0, 600, 14)` / `left: (0, 600, 6)`).
 8. **`move_player` took the fixture label, not the account name** (same
    stock batch): `sc_bad_omen_outside_village_never_converts_but_converts_on_
    return` called `b.move_player(&c, "Omen2", ...)` — the village fixture's
    label argument is UNUSED (`village(b, _name, ...)`,
    `edge_raid_support.rs:336`); the player is the fixed `OP = "SpawnOp"`
    account (`setup` = `b.join(OP)`, `edge_spawn_support.rs:43,95-97`). On
    stock the tp replied "No entity was found" and the witness halted at the
    harness ENV assert (`harness/stock.rs:608`) with a cascading
    PoisonError. Both call sites fixed to `OP`. Same family as revision 1
    (label vs account name) — a slice bug, not a missing functionality.
 9. **The bottle completion contract — an observed-vs-source divergence and
    two position/ordering fixes** (stock-run observation,
    `raid_stock_bottle.log` batch 1, 2026-12-12: all 3 bottle witnesses
    failed the shared `assert_completion` cluster; the effect row itself —
    amp pass-through, duration 120000, flags 12, completion tick — PASSED as
    derived):
    - **`entity.generic.drink` never arrives.** The unz source derives it
      twice: mid-use (`ItemStack.onUseTick` :1192-1197 →
      `Consumable.shouldEmitParticlesAndSounds` :121-127 →
      `emitParticlesAndSounds` :96-119 — vol 0.5, pitch
      `Mth.randomBetween(0.9, 1.0)`) and at completion
      (`Consumable.onConsume` :62 → the same emitter, before the
      ConsumableListener effect grant at :68-70). The RUNNING reference
      server sent ZERO `entity.generic.drink` packets across the whole
      window (mark → UseItem → 32-tick use → completion) in 3/3 observed
      completions (amps 0/2; harness sound table: `entity.generic.drink` =
      registry id 701, `generated/ids.rs`). Every other `onConsume` step is
      present in the exact source order (effect ADD → soundOnAdded 1910 →
      dispose 1194 → ContainerSlot), so the divergence is specific to the
      drink-sound emission. Resolution: the witness asserts the RUNNING
      server (the parity bar) — a STRICT NEGATIVE (zero drink sounds
      anywhere in the window) with the divergence cited inline; the
      source-derived expectation is documented here, not asserted. If a
      future reference build starts sending the drink sound, the witness
      goes red and the divergence resolves in the other direction.
    - **Dispose position**: `PlaySoundConsumeEffect.apply` :27-30 plays at
      `user.blockPosition()` and `Level.playSound(BlockPos)` :364-366 adds
      +0.5 on EVERY axis — wire (coord×8): observed [4, 516, 4] =
      (0.5, 64.5, 0.5) for the fixture player at (0.5, 64.0, 0.5). The old
      expectation compared against the raw block position ([0, 512, 0]) —
      conflating the call argument with the wire encoding. Fixed to
      ((floor(c) + 0.5) × 8).
    - **soundOnAdded row added**: the effect grant's application sound
      (`event.mob_effect.bad_omen`, id 1910 — `MobEffect.onEffectAdded`
      :102-106 via `MobEffects.java:50` `withSoundOnAdded`) plays at the
      EXACT entity position (`Entity.playSound` :1604-1608 — getX/getY/getZ,
      no +0.5; observed [4, 512, 4]), vol 1.0, pitch 1.0, source PLAYERS.
      It replaces the absent drink-sound position check with an equivalent-
      precision positional assertion on a packet that actually exists.
    - **Order**: the completion chain is event9 < effect < dispose (the
      drink slot drops out). The three-slot match arm
      `(Some(a), Some(bx), Some(d)) if a < bx && bx < d => {}` is kept
      byte-identical so the m07 mutation anchor survives (re-verified
      unique; m05/m06 anchors untouched).

 10. **The ominous banner is a component patch on `white_banner`, not a
     distinct item** (stock-run observation, `raid_mut_leader.log` batch
     1, 2026-12-12: the leader witness failed on the item-name matcher —
     the pillager's HEAD slot held `white_banner`, and the matcher looked
     for `banner`; the remaining 7 wave-1 raiders… four raiders, all with
     the crossbow). Source: `Raid.getOminousBannerTemplate` :702-704
     builds `new ItemStackTemplate(Items.BANNER.white(),
     getBannerComponentPatch(...))` — the ominous identity is the PATCH:
     `banner_patterns` (8 (pattern, dye) pairs, :691), `tooltip_display`
     (`DEFAULT.withHidden(BANNER_PATTERNS, true)`, :694 — this is ALSO one
     of the two components behind the harness codec gap), `item_name`
     (translate `block.minecraft.ominous_banner`, :695 + :105) and
     `rarity` (UNCOMMON = 1, :697 — the second codec-gap component). The
     leader itself is the FIRST `canBeLeader()` raider in
     `RaiderType.VALUES` spawn order (VINDICATOR, EVOKER, PILLAGER, WITCH,
     RAVAGER — :887; `spawnGroup` :574-578; `setLeader` :775-779 also
     equips the banner + drop chance 2.0); NORMAL wave 1 = 4 pillagers
     (:887 index 0: PILLAGER 4, others 0 — observed: 4 raiders, all with
     the crossbow item 1491), so the expected leader (pillager) was right
     and only the item identity was wrong. Fixed: matcher `white_banner` +
     all four patch component IDs asserted present; the wire-verified
     VALUES (pattern/dye pairs in source order, tooltip_display {hide
     false, hidden [74]}, item_name key, rarity 1) are recorded in Open
     questions 1 + the mutation-copy evidence; value-level matching stays
     out of the test because it needs the proposed harness codec variants
     (the test must compile against the unpatched shared harness too).
     Also corrected the leader-message parenthetical to cite the
     `RaiderType.VALUES` order. Mutation impact: none (the m15 anchor
     `match slots.get(&5) {` line is unchanged — re-verified unique).
 11. **The join count scanned a window containing an f32-identical countdown
     collision** (stock-run observation, `raid_mut_join.log`, 2026-12-12:
     the join witness failed "exactly one join UPDATE_PROGRESS to
     (23N+24)/(24N+24) = 0.96666664"). The join arithmetic itself was FULLY
     validated by the observed stream: the countdown ran k/300 bit-exact to
     300/300 = 1.0; the damage burst emitted exactly the derived staleness
     chain 95/96, 94/96, 93/96 = (24N−i+1)/(24N) for i = 2..=4 (N = 4;
     `hurtServer` refreshes before the damage lands); the bar stayed silent
     from the burst to the join; and the join packet arrived with EXACTLY
     the expected value (116/120 = 0.96666664, t400). The failure was the
     COUNT's window: it scanned `events_since(mark)` (the main, wide mark),
     and the countdown stream contains **290/300 = 29/30 — the same rational,
     hence the same f32, as (23*4+24)/(24*4+24) = 116/120** (300 × 116/120 =
     290 is integral) → two matches → `joins.len() == 2`. Latent: the join
     batch had never run before (batch order); this was its first execution.
     Fix: the join count scans the POST-SUMMON window (`j_mark` — the very
     window the `step_until` predicate proved against); the silence check
     keeps the wide window (the burst→join interval spans marks — the
     collision packet is stamped with the bulk-step tick, ≤ f_d, so the
     `tick > f_d` filter excludes it). Doc LIMITS updated with the collision
     rationale. Mutation impact: none (the m16 anchor
     `(t - (i - 1) as f32) / t` lives in the burst computation — untouched,
     re-verified unique).
 12. **The hero-kill `/damage` syntax was malformed** (stock-run
     observation, `raid_mut_victory.log`, 2026-12-12: the victory witness
     failed at SETUP with
     `argument.resource.not_found[minecraft:by,minecraft:damage_type]`).
     The `DamageCommand` grammar is
     `/damage <target> <amount> [<damageType> [at <location>] | <damageType>
     by <entity> [<from <cause>]]]` (`DamageCommand.java:27-37`) — after
     `<amount>` the parser REQUIRES a damage-type resource; the bare
     `by` was parsed as a `minecraft:damage_type` id → not found. (`@s`
     would not resolve from a console command source either.) Fixed to
     `/damage <uuid> 100 minecraft:generic by SpawnOp`: `minecraft:generic`
     (`DamageTypes.GENERIC` :26/:79 — the combat slice's established type,
     `edge_effects_stock.rs:45`) + the established `by <player-name>` form
     (`edge_components_env.rs:249-253`: `damage_cmd ... "by {A_NAME}"`).
     The `by` form builds `new DamageSource(damageType, directEntity)`
     (`DamageCommand` :33-34) — the PLAYER is the direct entity, so
     `Raider.die` :137-139 still credits the hero kill → HOTV (the original
     design intent, now with a syntactically valid command). The join
     burst's `damage <uuid> 1.0` (no `by`) was always valid — the default
     generic form (:27-28) — and that batch was green. Doc updated;
     mutation impact: none (the m17/m18 anchors are in untouched regions —
     re-verified unique).

  13. **The bottle completion latency — root cause ESTABLISHED (gate-1
      round, 2026-12-12): a frozen-server PLAYER-TICKING artifact, systemic
      across the whole drink class** (probe steps b/c of the gate-1
      ACCEPT_WITH_RESIDUALS round; throwsaway probe source
      `edge_raid_probe_potion.rs` + log `raid_probe_potion.log`, preserved
      in the evidence area and under `staging/edge_raid_fix/`; NO slice
      bytes changed — this is a doc-only finding):
      - **The observation**: the witness's use-start flag (living-entity
        flags byte, EntityData index 8, Byte(1) — set by
        `startUsingItem` :3741-3758 via `setLivingEntityFlag(1, true)`
        :3729-3739) is stamped 4-5 game ticks BEFORE EntityEvent 9
        (t69→t74, t70→t75, t130→t134 in `raid_stock_bottle.log`, 3/3 across
        2 runs; probe: t44→t48, t49→t54) — but the source-exact use duration
        is 32 ticks.
      - **Step (b) — potion probe**: `minecraft:potion` carries the SAME
        `DEFAULT_DRINK` class (`Items.java:1571` → `Consumables.java:16` →
        `defaultDrink()` :36-38: consumeSeconds 1.6F → `consumeTicks()`
        :92-94 = (int)(1.6×20) = 32) and completed in **4** ticks vs the
        bottle's **5** ⇒ SYSTEMIC, not bottle-specific.
      - **Step (c) — the mechanism** (packet-level):
        1. The server main loop runs CONTINUOUSLY at 20 Hz real time, frozen
           or not (`MinecraftServer` loop :799-812 → `processPacketsAndTick`
           :1095-1108 → `tickServer` :1046-1070: `++tickCount` :1068;
           `waitUntilNextTick` :929 paces the loop).
        2. `TickRateManager.tick()` :64-70 sets `runGameElements = !isFrozen
           || frozenTicksToRun > 0`; `tick step 1` (`TickCommand` :163-172 →
           `ServerTickRateManager.stepGameIfPaused` :42-50) sets
           `frozenTicksToRun = 1` → exactly ONE "normal" loop iteration.
        3. Inside `ServerLevel.tick` :334, `runs = runsNormally()` :340 gates
           the WORLD: `tickTime()` :366-368 (game time advances ONLY here),
           `raids.tick` :382-384, block/fluid ticks :371-379.
        4. The ENTITY loop :413-436 is NOT `runs`-gated — only
           `isEntityFrozen` :415, and `TickRateManager.isEntityFrozen`
           :72-74 = `!runsNormally() && !(entity instanceof Player) &&
           passengers <= 0`: **PLAYERS ARE NEVER FROZEN** (also exempt from
           the tick-range check, :419). So while frozen, EVERY loop iteration
           (~50 ms real) ticks the player: `Player.tick` →
           `LivingEntity.tick` :2912-2914 → `updatingUsingItem` :3664-3668 →
           `updateUsingItem` :3711-3717 → `--useItemRemaining`.
        5. The use therefore burns its 32 decrements in REAL time (~32-36
           loop iterations ≈ 1.6-1.8 s), while the game-time stamps advance
           only on the ~4-5 stepped iterations the harness issues. The
           "5-tick interval" is the game-time delta between the send stamp
           and the completion stamp — NOT the use duration.
      - **Packet evidence**: (a) the empty-clocks SetTime pair per window
        (`SetTime { clocks: [] }`) = `forceGameTimeSynchronization` on
        `tickCount % 20 == 0` (`MinecraftServer` :1200-1204 → :1278-1284,
        `Map.of()`) — TWO syncs 20 iterations apart prove ≥20 loop iterations
        per window (under a step-only-ticking model `tickCount` would advance
        ~4-5 per window and the %20 sync could not fire twice); (b)
        `Other { id: 131, len: 1 }` once per game tick =
        `ClientboundTickingStepPacket` (`updateStepTicks` :38-40 broadcast on
        each `tick step`) — one step per game tick, no driver double-step;
        (c) server game-time readouts agree with the stamps (44→48, 49→54);
        (d) the probe's full non-truncating dumps show zero drink sounds in
        both windows.
      - **The validator's three candidate mechanisms, resolved**: (1) "the
        anchor observable is not the use start" — REJECTED: the flag-ON stamp
        equals the send-tick readout (44==44, 49==49; the UseItem packet is
        pumped in `processQueuedPackets` :1101 BEFORE that iteration's
        `tickServer`, and the flag is set within it) — the observable IS the
        use start. (2) "the harness tick driver double-steps
        updateUsingItem" — REJECTED as stated (one `tick step 1` = one normal
        iteration; `updateUsingItem` decrements exactly once per call, :3713);
        the corrected form IS the mechanism above: the driver's steps do not
        gate the player's use countdown AT ALL. (3) "the interact packet's
        use-start precedes the observable" — REJECTED: same-tick stamps.
      - **jar == unz == RUNNING server**: `reference_server.py:135` launches
        `.tools/mc-26.3/versions/26.3/26.3.jar` — the exact jar the
        coordinator's step-(a) javap diff matched to unz (`defaultDrink()`
        bytecode = `consumeSeconds(1.6f)` + DRINK + GENERIC_DRINK +
        `hasConsumeParticles(false)`; `OMINOUS_BOTTLE =
        defaultDrink().soundAfterConsume(OMINOUS_BOTTLE_DISPOSE)`;
        `consumeTicks = (int)(consumeSeconds × 20)` = 32). The 32-tick
        initialization is certain; the latency anomaly is in the DRIVE, not
        the item data.
      - **Why the raid witnesses are UNAFFECTED**: `raids.tick` IS
        `runs`-gated (`ServerLevel.tick` :382-384) and non-player entities
        ARE frozen between steps (`isEntityFrozen` :72-74) — raid countdown,
        wave cadence, raider behavior and the boss-bar arithmetic advance
        only on stepped iterations, which is exactly what the exact-tick
        witnesses assert. The artifact is confined to player-side per-entity
        tick paths (use countdowns; eating/drinking/charging durations
        generally). FUTURE AUTHORS: never derive a use-duration tick
        arithmetic from frozen+stepped game-time stamps.
      - **F1 disposition**: the witness's ANCHORED design is VALIDATED — the
        completion tick is OBSERVED and anchored (field assertions key off
        it), never asserted against a derived value; the 40-tick
        `step_until` window bounds the wait and fits (completion lands after
        4-5 stepped ticks; the real-time countdown finishes in ~1.6 s
        regardless of stepping). The stale rationale comment at
        `edge_raid_bottle.rs:178-181` ("source-exact completion is send-tick
        + 32/33 …") is superseded by this revision — it is COMMENT-ONLY and
        is reported for a follow-up patch, NOT applied (slice bytes are
        untouched this round; any slice-byte change would need the fresh-
        session re-audit). Revision 9's window description ("mark → UseItem
        → 32-tick use → completion") is superseded on the timing
        interpretation; the observation records stand.
      - **F2 refinement**: under the established mechanism the use ran its
        FULL 32 decrements, so `remaining` passed 24/20/16/12/8/4 →
        `shouldEmitParticlesAndSounds` (:121-127: waitTicks =
        (int)(32×0.21875) = 7, fires when `used > 7 && remaining % 4 == 0`)
        gave 6 mid-use emission opportunities, plus the completion-time
        emission (`onConsume` :62 → `emitParticlesAndSounds` → :118
        `user.playSound(GENERIC_DRINK, 0.5, pitch)`) = **7 attempts — all
        missing from the wire** while 1910/1194 (same `playSeededSound`
        pipeline, same tick, same player, distance 0) were delivered. The
        completion-time miss CANNOT be timing-explained (it fires at any
        duration). Source-side delivery is certain: `Entity.playSound`
        :1604-1609's `isSilent` gate is false (`Entity.java:1618-1620`
        DATA_SILENT; `setSilent` callers: NBT-load :2358 +
        `ConversionType.java:158` only), `Level.playSound` :364-394 is
        gate-free, `ServerLevel.playSeededSound` :1127 broadcasts at range
        `getRange(0.5)` = 16.0 (`SoundEvent.java:40-42`) with the player at
        distance 0 (`PlayerList.broadcast` :670-685). The divergence is
        confined to the running server's `Entity.playSound`/GENERIC_DRINK
        path — open question 5; governance in the Defects table
        (ENT-edge_raid-05): the strict negative is an INTERIM bar; unz is the
        contract of record; the parity-bar ruling is the suite owner's at
        integration.
      - **Probe hygiene**: the probe is a THROWAWAY (registered only in the
        mutation copy; authoring copy untouched); its source + log are
        preserved for the validator (`staging/edge_raid_fix/` carries copies
        alongside this doc); it ran green (exit 0, 16.28 s) on the shared
        harness bytes (no codec patch needed — no equipment packets in the
        use windows).

## Recovery provenance (2026-12-12 coordinator incident)

The authoring copy (isolated working copy) was deleted by a coordinator
cleanup pass (zsh word-splitting bug in a keep-list check; no APFS snapshots
existed). The slice was recovered byte-faithfully WITHOUT reconstruction from
memory: the OpenCode session DB (`opencode.db`, `session_part`) retains the
full tool-call history of the authoring session, from which
`raid_recover_extract2.py` extracted ALL 138 mutating operations in true
timestamp order — the 7 original writes, the 115 write/edit refinements
(including the pre-checkpoint `sed -i`/python mutations the edit history alone
does not carry: the `clear.failed.single` → `clear.specific.failed` key fix,
the `sc_` scenario-fn renames, the wave-cadence 300→299 corrections, the
`stock_only(b, ...)` signature fix), and the 9 real rustfmt runs — then
`raid_replay2.py` replayed them onto a freshly recreated isolated copy.
Verification: per-file line counts match the pre-incident state exactly
(support 879 / omen 523 / bossbar 588 / waves 643; persist 238 = 240 minus
the v1→v2 message shortening; bottle 490 = 440 + the cmd_flex helper); the
shard4-reported failure sites reproduce at their exact line numbers
(`edge_raid_bottle.rs:150` = the amp-component panic); `rustfmt --check`
clean; one replay op was excluded (the single `status=error` edit attempt
superseded by its immediate retry). `raid_smolmc_shard5` re-confirms the
shard4 surface (1 green + 14 SETUP + 3 MISSING) on the recovered bytes.
LINE-REF NOTE (gate-1 round): the `:150` above is the RECOVERY-era byte —
the FINAL delivery bytes (manifest `f6c34c61`) carry the identical panic
message at `:158`; later revisions moved the site. The definitive final-bytes
SmolMC shard run closes at integration (the gate-2 driver produces the
definitive surface).

## Harness issues and requests

The slice registers only in its isolated copy (`entities/mod.rs`
append-only) and adds no shared-harness changes. The persist file declares
an area-local `dual_rst!` (twin of the world slice's restart macro) because
the shared `dual!` cannot own a restartable backend.

**BLOCKER (proposed patch, NOT applied here): `tooltip_display` (type 18)
has no harness codec.** The wave-1 raiders' equipment sync
(`SET_EQUIPMENT`, packet 0x68) carries items whose component maps include
`tooltip_display` (`TooltipDisplay.java:14-21` — BOOL `hide_tooltip` + a
collection of hidden `DataComponentType` ids; it is part of
`COMMON_ITEM_COMPONENTS`, `DataComponents.java:483`, so EVERY item can
carry it). `read_component` (`harness/packets.rs:331`, fallback
:617-621) has no codec for the name → DecodeError → `assert_healthy`
(`harness/mod.rs:1250-1257`) fails the test. Evidence:
`raid_stock_countdown.log` (run #3, 2026-12-12 07:40): two identical errors
at tick 377 (= ADD_tick+299, the wave-1 spawn tick); the countdown test's
OWN assertions all passed before the audit fired. Every remaining long
batch spawns wave 1, so all 8 are blocked by the same gap.

Proposed minimal isolated patch (additive, `harness/packets.rs` only —
seven data-component codecs, every wire format traced from unz, no guess):
`staging/edge_raid_harness_item_component_codecs.patch` —
- `tooltip_display` (`TooltipDisplay.java:20`: BOOL + VarInt-counted
  collection of `DataComponentType` ids — `ByteBufCodecs.registry`,
  `DataComponentType.java:20-22`),
- `rarity` (`Rarity.java:14,20-22`: VAR_INT id 0..3),
- `lore` (`ItemLore.java:26`: `list(256)` of ComponentSerialization —
  the harness's existing NBT text model),
- `use_effects` (`UseEffects.java:15`: BOOL + BOOL + FLOAT),
- `break_sound` (`DataComponents.java:366-368`: SoundEvent holder — the
  existing `read_sound_ref`),
- `attack_animation` / `interact_animation` (`SwingAnimation.java:17` +
  `SwingAnimationType.java:14,18`: VAR_INT type id + VAR_INT duration).

**VERIFIED in the throwaway mutation copy** (authoring/shared bytes
untouched — cmp-checked): `raid_mutcopy_verify.log` (first iteration:
`tooltip_display` codec fixed the first gap, exposing `rarity (12)` —
one unknown component per packet per run, since a DecodeError drops the
whole packet), `raid_mutcopy_verify2.log` (extended patch: countdown
witness **ok, exit 0**, 145s — all derived countdown assertions included).
The remaining 8 long batches run there under the patched harness
(`raid_mutcopy_stock_runs.sh` → `raid_mut_*.log`); any slice-expectation
bugs they expose are fixed in the authoring copy and resynced. If the
patch is accepted, the authoring-copy stock suite re-runs unchanged.

## STATUS

**gate-1 validated — ACCEPT_WITH_RESIDUALS (automated review, 2026-12-12;
fresh non-author validator: "the slice's source work is exceptional"; the
CME two-tick contract fully holds with the derivation↔observation tie-out;
all 7 harness wire formats independently re-derived; mutation evidence
audited 19/19; recovery provenance GOOD) → fix round (F1 root cause
ESTABLISHED: the ~5-tick drink completion is a FROZEN-SERVER PROBE ARTIFACT
— the entity loop is not runs-gated and isEntityFrozen excludes players,
TickRateManager:72-74 — NOT a vanilla divergence; the witness's anchored
design VALIDATED; F2 refined: 7 emission attempts all missing,
capture-artifact weakened not excluded, OQ-5 tracks) → INTEGRATED in
`d9ef2b3`. Four-gate record: gate-1 source ACCEPT (blocking EMPTY; residuals
F1-F6 resolved/ruled); gate-2 integrated-tree slice 1/17/18 rc=101 ==
shard4/5 EXACTLY (closes F6) + entities 145/590/454 == sounds-era + raid
EXACTLY — ZERO discrepancies, 0 regressions; gate-3 stock 18/18 (omen 6/6 +
bottle 3/3 authoring; 9 long witnesses green under the harness patch);
gate-4 mutations 19/19 KILLED (guard line + running-1-test + observed-value
kills + RESTORED-CMP-OK; 1 INVALID archived honestly). HARNESS PATCH
integrated EXPLICITLY (packets.rs, 7 additive codecs; disclosure: 2/7
empirically necessary — tooltip_display + rarity; 5/7 preventive-grounded
COMMON_ITEM_COMPONENTS members; zero existing-behavior change). F2
PARITY-BAR RULING (coordinator, suite owner): the drink-sound strict
negative accepted as an INTERIM DIFFERENTIAL BAR conditioned on (a) Defects
row ENT-edge_raid-05 tracking, (b) unz REMAINS THE CONTRACT OF RECORD —
observation-overrides-source never generalizes silently, (c) the
capture-artifact caveat stands (OQ-5), (d) bottle-family Approved-contract
promotion DEFERRED until OQ-5 resolves. Coordinator comment-only follow-up:
bottle.rs:178-181 stale "source-exact 32/33" comment REPLACED with the
mechanism-accurate text (comment-stripped equivalence proven; f6c34c61 →
cb387ee4 — the note below saying it is "reported, not patched" is superseded
by this integration; light-re-audit class per the validator's fold precedent).
The delivery-time narrative below is accurate at its run times:

**State of the slice at delivery + the gate-1 fix round**:

- **Bytes**: 6 slice files + `entities/mod.rs` registration + this area
  doc, revisions 1-13; rustfmt-clean (edition 2024); gated compile green
  (`raid_check13`). The gate-1 (ACCEPT_WITH_RESIDUALS) round changed the
  DOC ONLY — no slice `.rs` byte changed (the probe is a throwaway in the
  mutation copy; the stale `edge_raid_bottle.rs:178-181` comment is
  reported, not patched — any slice-byte change would need the fresh-session
  re-audit).
- **Stock witnesses**: all 18 validated — omen ×6 + bottle ×3 GREEN on the
  authoring copy (run #3); the 9 long/exact-tick witnesses GREEN on the
  throwaway copy under the PROPOSED harness codec patch (see Harness
  issues). The authoring-copy suite for the 9 long batches is BLOCKED by
  the shared-harness codec gap until the patch is accepted (then it re-runs
  unchanged).
- **SmolMC shard surface** (definitive for the shard4-era bytes,
  `raid_smolmc_shard4/5.log`): 1 genuine green (omen expiry) + 14 uniform
  SETUP masks (villager summon — no villager/illager MobKind) + 2 MISSING
  (consumable use / drink completion) + 1 MISSING (component sync —
  non-default amplifier must ride the wire). No slice-side reds remain. The
  final-bytes shard run closes at integration (gate-2 driver).
- **Mutation controls**: 19/19 KILLED with observed-value-bearing failure
  messages (Negative/mutation section; 15 single-line + 4 `@file` anchors).
- **Gate-1 round (2026-12-12)**: bottle-family root cause ESTABLISHED
  (revision 13 — frozen-server player ticking; the 4-5-tick completion is
  a real-time countdown under game-time stamps, systemic across the drink
  class; jar==unz==running verified). Defects table extended to five rows
  (ENT-edge_raid-04/05 = the stock-side divergences, INVESTIGATE/DISCREPANCY
  with the governance note: the drink-sound strict negative is an INTERIM
  bar; unz is the contract of record; the parity-bar ruling is the suite
  owner's at integration — coordinator ruling: interim bar accepted pending
  root cause, defect rows are the tracking mechanism). Not-covered count
  reconciled to 16 (the 12 + the validator's 4 micro-branches).
- **Open for the parent**: the harness codec patch proposal (acceptance
  unblocks the authoring-copy long-batch re-run and enables value-level
  banner assertions), the five defects (ENT-edge_raid-01..05), the F2
  parity-bar ruling, the comment-only follow-up for
  `edge_raid_bottle.rs:178-181`, and the exclusions list. Nothing here is
  integrated.
