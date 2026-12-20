# Warden and Creaking

**Gate-1 validated — ACCEPT_WITH_RESIDUALS (blocking set EMPTY; automated non-author review + targeted re-audit, 2026-12-15, NOT independent human review).** Twelve paired scenarios and three offline checks (`27` registered tests). See the module-level inventory in `edge_tax_monsters_melee_support.rs` for wire fields, data tags and timing. Current execution status is recorded in the [checkpoint](../HANDOFF.md).

## Warden coverage

| Row | Source | Trigger and observable |
|---|---|---|
| W1–2 | Warden.java, AngerLevel.java, AngerManagement.java and VibrationSystem.java | Anger thresholds and projectile branches, with vibration destinations, timing, sounds and client anger |
| W4 | Warden.doHurtTarget | Impact sound, attack event and zombie death |
| W5 | WardenAi.java and Digging.java | Digging pose, damage denial and removal |
### Warden revision following stock round 3

Status is awaiting validation. These rows preserve the natural activation path. They need a new run on stock and SmolMC, fresh mutation anchors and non-author review. No changed test has inherited the old run's verdict.

| Source | Branch and prerequisites | Expected observation | Evidence and limits |
|---|---|---|---|
| Warden.java 284–286,409–413, MobEffectUtil.java 56–66 | Persistence and dig cooldown, survival player seven blocks from the contained warden, then 33 | Amplifier 0, duration 260, 120 ticks between applications, zero applications outside | W-3. The earlier failed summon check included a leaked admin fill reply. The recovered fill helper drains it. The 16 in EntityTypes.java 341 is in chunks, per ChunkMap.java 1281. This probes two distances, leaving the exact boundary open. |
| LivingEntity.java 869–886,1061–1075, ServerPlayer.java 1851–1877, ClientboundUpdateMobEffectPacket.java 14–47 | Darkness absent or removed vs active refresh | Addition sets only bit 8. Refresh sets zero. Removal changes which byte is required at the next application. | W-3. Stock world freeze leaves players ticking. The test reads the actual removal sequence and checks every interval and flags byte. |
| TickRateManager.java 72–73, ServerLevel.java 415, ServerPlayer.java 668, LivingEntity.java 3323, Entity.java 1032–1038, SculkShriekerBlock.java 54–78 | Natural step-on, **immediate departure** before world tick 90, separated activations | Four complete off/on/off state cycles. Every activation sends local level event 3007, data 0 at the shrieker (ServerLevel.java 1173–1184) | W-6. Waiting on top until expiry permitted re-triggering after the 200 player tick cooldown, even inside a wait of 90 stepped world ticks. This mechanism explains the earlier extra tracker increment. The test checks event ordering and bounds the wait, not the exact 90-tick boundary. |
| SculkShriekerBlockEntity.java 45–56,125–202 and WardenSpawnTracker.java 71–127 | Natural 1→4 ladder, no other nearby warden, flat world | One response per rung with fresh darkness, CLOSE/CLOSER/CLOSEST at 5.0/1.0 then a successful spawn instead of LISTENING_ANGRY | W-6. Each rung uses its own event mark so older replies cannot satisfy it. Level 4 has a fallback sound if all spawn attempts fail. This tests the successful summon path. |
| SpawnUtil.java 23–52, EntityType.java 159–179, Warden.java 132–133,156–158,488–497, ServerEntity.java 337, ClientboundAddEntityPacket.java 36–37,74–85, Emerging.java 22–31 | TRIGGERED, EMERGING then STANDING | Exactly one paired warden on rung 4, data 1, XZ offsets within 5, Y within 6, emergence sounds, damage denied then accepted | W-6. Random spawn position is bounded. The prior claim that data could not be derived was incorrect. |

Earlier SmolMC failures were MISSING. W-1 through W-5 stopped at commands.summon.failed and W-6 placed the shrieker but did not observe its first activation. Later checks were masked. These observations must be reconfirmed on the new snapshot. Earlier stock run 3 passed W-1, W-2, W-4, W-5 and failed W-3 and W-6. The old mutation script's W-3 and W-6 anchors are stale.

## U9 unmask (warden) — 2026-12-20, author ent-unmask-u9 @ ecbdab1

The warden `/summon` SETUP MASK (support module doc, old `edge_tax_monsters_melee_support.rs:395-422`) was STALE: `MobKind` is now a 39-kind roster and WARDEN is rostered (`replication/mobs.rs:114-118` variant, `:201` `from_name`, `:462` hostile, `:483` fire-immune). The mask was EMERGENT (the shared `summon` → `ok()` precondition, `edge_spawn_support.rs:353-362`), so it self-lifted with ZERO test-body change (U1 precedent). Cite re-verification at the pin: `/summon` refusal `commands.summon.failed` is now `handlers.rs:1505-1507`, peaceful refusal `:1509-1511`; harness difficulty is EASY id 1 (`gamerules.rs:185`), NOT peaceful, so the hostile warden summon is allowed. The warden wire chain was re-derived from unz: Entity(0-7) → LivingEntity(8-14, health=9) → Mob(15) → PathfinderMob(0) → Monster(0) → `Warden.CLIENT_ANGER_LEVEL` = **index 16** (`Warden.java:88`, `defineSynchedData:222-225`; mechanism `ClassTreeIdRegistry.define:41-47`, declaration-order) — the support `IDX_WARDEN_CLIENT_ANGER=16` is correct at the pin. Creaking is ABSENT from the roster (grep rc=1) and its legs STAY masked.

Per U2 ruling the setup is just `/summon minecraft:warden` (now rostered) — the setup SUCCEEDS (the final-bytes SmolMC run logged 15× `commands.summon.success`, 0× `summon.failed`), so every absence discovered in-assertion is a DEFECT RED, not setup-blocked. The six rows now execute their real assertions and each fails at its FIRST positive warden-mechanic observation. Production carries ONLY the combat-lane sonic boom on a direct hurt (`combat.rs:1641`, `mobs.rs:2303-2329`; deduped by `combat/edge_residual_mobs.rs::sonic_boom`); the vibration system, anger ladder / CLIENT_ANGER sync, darkness aura, FIGHT/melee AI, dig/emerge poses and sculk-shrieker BE + triggered spawn are all ABSENT (grep-verified). Class MISSING per row (vanilla behaviour wholly absent, not implemented-then-different). Stock-first 6/6 passed threads=1 (exit 0). No gate-4 mutation round (pre-existing stock-backed law rows).

| Row | SmolMC outcome (final bytes) | First failure | Class |
|---|---|---|---|
| W1 `warden_anger_ladder_calm_to_agitated` | RED | `tendril click #1 (anger 35 reception)` not observed ≤30t — no vibration system | MISSING |
| W2 `warden_projectile_vibration_anger_branches` | RED | `tendril click #1 (PROJECTILE_SHOOT reception)` not observed ≤45t — no vibration | MISSING |
| W3 `warden_darkness_aura_radius_and_cadence` | RED | aura darkness applications `[]` over 250t — no darkness aura | MISSING |
| W4 `warden_melee_impact_zombie_kill` | RED | `the warden's EntityEvent 4 (melee impact)` not observed ≤30t — no melee AI | MISSING |
| W5 `warden_dig_lifecycle_and_invulnerability` | RED | `warden A's DIGGING pose (index 6 = 14)` not observed ≤30t — no dig AI | MISSING |
| W6 `warden_shrieker_warning_and_triggered_spawn` | RED | `the SHRIEKING=true transition (activation 1)` not observed ≤10t — no shrieker BE | MISSING |

SmolMC final-bytes shard: `0 passed; 6 failed; 6 ignored` (exit 101, threads=1, 7.60s; the 6 ignored are the stock witnesses). Flips by NAME: pre-unmask (2026-12-15 gate-2) all six smolmc rows were already RED (W1-5 `commands.summon.failed`; W6 SHRIEKING await) and post-unmask all six remain RED — NO inherited pass→fail flip; the failure MECHANISM changed from setup-mask to defect-red. Stock witnesses 6/6 pass (no flip). Evidence: `.agent-state/agent/runs/unmask-u9-gates/` (gate-1 rustfmt+cargo check baseline/final, stock-first 6/6 threads=1, smolmc final 0/6). Status: Awaiting validation (all six rows remain red defect contracts; the stock witnesses carry the contract).

## Creaking candidate

Awaiting validation. Six pairs in edge_tax_monsters_melee_creaking. Existing historical stock names use stock_creacking_. Keep the original spelling when filtering. No production change or new dependency.

| Row | Source under unz/net/minecraft | Trigger and observable | Historical stock run 3 |
| --- | --- | --- | --- |
| C1 | world/level/block/CreakingHeartBlock.java:71-108 and entity/CreakingHeartBlockEntity.java:106-158 | Aligned versus misaligned logs and day versus night change heart state. Capture the night transition from before the time command. | Passed before revision |
| C2 | CreakingHeartBlockEntity.java:119-134,224-238 | Night permits protector pairing, home position, event 60 and range-qualified spawn sounds. | Passed |
| C3 | world/entity/monster/creaking/Creaking.java:150-187 and CreakingHeartBlockEntity.java:250-328 | Player hit emits 66, resin and sway without lost health. Bypass damage kills. Require the initial trail burst and emitter pairs. | Passed |
| C4 | CreakingHeartBlockEntity.java:357-379 and Creaking.java:290-338 | TNT tears down after twitch. Air with destroy triggers immediate teardown. The historical timing band is coarse and does not establish a one-tick boundary. | Passed |
| C5 | Creaking.java:221-249,472-517 and world/entity/LivingEntity.java:1867-1886 | Gaze activates and freezes. Averted gaze unfreezes. Departure deactivates beyond sound range. | Passed before revision |
| C6 | CreakingHeartBlockEntity.java:106-107,136-143 and Creaking.java:316-332,369-393 | Daylight removes the first protector. Sustained eye overlap at night removes the second with two crumble packets, no health loss, no twitch and no unfreeze. | Failed before revision |

**Historical evidence.** The prior six SmolMC tests reached heart placement and stalled on the first UPROOTED transition. C1 timed out after 8 ticks. C2–C6 hit the shared 12-tick setup bound. Class MISSING, setup masked beyond that gate. Historical stock passed C1–C5. The old C6 timeout persisted in one of three diagnostic runs even at 400 ticks. The two successful diagnostic observations were 120 and 117 ticks from the first event after entry. Diagnostic panics are not passing tests.

**Correction.** With a random spawn, either the eye can miss the wandering protector or the logs can obstruct its sightline. Marking after teleport can miss the first metadata change. On both backends the fixture now controls line of sight in a flat lane at z = 12.5, freezes the observed protector before overlap and requires both metadata changes. The setup resets movement speed to its species base before testing movement. There is no stock-only position parser or silent zero fallback. EntityTypes.java:198,354 supplies dimensions. Pitch +89 looks down. Inside the box that intersects the lower gaze target. The timer checks the previous value against zero with strict less-than and post-decrement. A reset of 20–24 produces 22–26 ticks between evaluations. The fifth consecutive overlap check occurs after four full intervals and up to five. C6 rejects removals through step 87 and requires removal by step 130. These are source-derived bounds with unknown sampling phase. They cannot distinguish every off-by-one defect.

**Pending.** Run scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_monsters_melee_creaking:: -- --test-threads=1 and the same filter with --ignored --test-threads=1 on matching stock. Fresh review and mutation checks remain pending. The previous textual mutation anchors m32, m33 and m39 need rebasing. Include a wrong crumble count, a wrong metadata index and an inverted early-removal guard. No historical result validates the revised bytes.

## Decoder coverage

The test harness reads the three target doubles, signed colour and VarInt duration from `core/particles/TrailParticleOption.java:16` and `world/phys/Vec3.java:27–37`. C3 now fails on all decode errors. `CreakingHeartBlockEntity.java:84–103,250–275,330–351` sends 20 initial inward trails followed by outward and inward pairs. The test checks the observed prefix through the first hurt sound, including both directions, the heart endpoint, duration 10–49, zero spread and speed, flags and count. It does not claim the full 50-tick sequence. The offline decoder test includes truncated prefixes and a multi-byte duration. The other two offline checks cover anger thresholds and heart states.

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_monsters_melee_ -- --test-threads=1`. Repeat with `VL_REFERENCE_ROOT="$PWD" ... -- --ignored --test-threads=1` on matching stock.

## Final validation, defects, and mutation evidence (2026-12-15)

- **Gate-1 (automated non-author review + targeted re-audit):** `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY). Initial `REJECT` on W-1 dead `if post.len() >= 2` / 35-tick `rows_pre` conditional resolved by stepping 40 ticks pre-fire-#2 and 20 ticks post-`ev_post`, plus `voicePitch` checks on W-1 (`listening_angry`) and C-2 (`creaking.spawn`/`ambient`) and `support.rs` citation fixes.
- **Gate-2 (SmolMC):** `3 passed; 12 failed; 12 ignored` (`trail_option_boundaries`, `edge_tax_monsters_melee_anger_level_mapping`, `edge_tax_monsters_melee_heart_state_table` pass; W-1..W-5 fail at `/summon minecraft:warden` `commands.summon.failed`, W-6 fails awaiting `SHRIEKING=true` on `sculk_shrieker`, C-1..C-6 fail awaiting `creaking_heart` `UPROOTED -> DORMANT/AWAKE` transition).
- **Gate-3 (Live unmodified Stock 26.3):** `12/12 PASSED` (`creaking` 6/6, `warden` 6/6, with targeted stock re-runs passing after the W-6 `POSE_STANDING | POSE_SNIFFING | POSE_ROARING` exit fix, W-1/C-2 fixes, and W-4 `time_set(18000)` daytime-sunburn fix).
- **Gate-4 (Mutations):** Mutating `C6` `crumble_counts` `[100, 10]` to `[100, 9]` killed `stock_creacking_daytime_teardown_and_stuck_gate` (`rc=101`) while companion `stock_warden_melee_impact_zombie_kill` remained green (`1 passed; 1 failed`). Decoder mutation on `read_trail` duration killed `trail_option_boundaries`.

| ID | Class | Test name(s) | Vanilla expectation & source | Observed behaviour | Minimal reproduction |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_tax_monsters_melee-01 | `MISSING` | `warden_anger_ladder_calm_to_agitated`, `warden_darkness_aura_radius_and_cadence`, `warden_dig_lifecycle_and_invulnerability`, `warden_melee_impact_zombie_kill`, `warden_projectile_vibration_anger_branches` | `SummonCommand` spawns `warden` with NBT | U9 UNMASK: `/summon minecraft:warden` now SUCCEEDS (39-kind roster; 15× `summon.success`, 0× `summon.failed`); each row fails at its first warden-mechanic observation — vibration/anger-ladder/darkness-aura/melee-AI/dig-AI absent (production carries only the combat-lane sonic boom on direct hurt). See the U9 section. Pre-U9 this row was a `commands.summon.failed` setup mask. | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_monsters_melee_warden:: -- --test-threads=1` |
| ENT-edge_tax_monsters_melee-02 | `MISSING` | `warden_shrieker_warning_and_triggered_spawn`, all 6 `edge_tax_monsters_melee_creaking` scenarios | `sculk_shrieker` and `creaking_heart` block-entity state machines trigger & spawn | Warden shrieker: shrieker places but the `SHRIEKING=true` transition never fires (no sculk-shrieker BE) — U9 final-bytes red. Creaking legs UNCHANGED (absent from roster, stay masked): blocks remain static; state-transition awaits time out | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_monsters_melee_ -- --test-threads=1` |
