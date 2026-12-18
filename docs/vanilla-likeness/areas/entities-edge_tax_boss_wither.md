# Area: `entities::edge_tax_boss_wither_*` — Wither boss lifecycle

**Status: gate-1 validated — ACCEPT (2026-12-15, automated non-author review incl.
changed-rows re-audit; NOT independent human review); integrated on main (`1566d74`,
local, NOT pushed).** The 11 SmolMC reds are the documented defect reports
(W1 summon masks + W2 placement reds), not weakened.

Mode: EXPAND (test-only). Production untouched; all failures are defect reports.
Delivered inside the isolated authoring copy; staged under `staging/` with a sha256 manifest.

## Scope

Wither boss lifecycle on stock vanilla 26.3: boss-bar ADD/progress/REMOVE,
the 220-tick spawn-charge (invulnerability gate + end-of-charge explosion),
the skull volley (witherSkull damage + Wither effect), unconditional effect
immunity, hurt-triggered block destruction, and the death drops (custom
nether star + 50-XP split). New files (copy only, prefix
`edge_tax_boss_wither_`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_boss_wither_support.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_boss_wither_bar.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_boss_wither_combat.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_boss_wither_loot.rs`
- `crates/sessions/src/vanilla_likeness/entities/mod.rs` — 4 registration lines:
  `mod edge_tax_boss_wither_bar; mod edge_tax_boss_wither_combat; mod edge_tax_boss_wither_loot; mod edge_tax_boss_wither_support;`

## Authoring decisions (accepted by the coordinator)

1. **Charge-explosion correction**: the 7.0F explosion at `WitherBoss.java:261`
   is the **spawn-charge** explosion (fires when `invulnerableTicks` reaches 0),
   NOT a death explosion. `WitherBoss` has no `die()` override and no death
   explosion exists in this source. The slice name/brief wording "death
   explosion" is superseded by this reading.
2. **Blue-wither (powered) arrow immunity — SUPERSEDED (now COVERED)**: originally
   excluded on "the harness exposes no aiming path"; the premise was REFUTED in
   review — aiming primitives exist (`out::use_item(hand, seq, yaw, pitch)`
   `harness/packets.rs:2193` + `player_action(RELEASE_USE_ITEM)`, used across the
   combat slice). The scenario `wither_powered_ignores_player_arrows` was added and
   passes on stock: `isPowered()` (`WitherBoss.java:547-549`) gates arrow damage in
   `hurtServer` (:467-472); powered A rejects a player-fired arrow (no DamageEvent /
   health row) while unpowered control B takes it through the identical pipeline.
   Source note: wither SKULLS are NOT covered by the gate
   (`AbstractHurtingProjectile extends Projectile`, :21).
3. **Dedup inventory (accepted)**: attributes already pinned by
   `attr_base_matrix.rs:250-253` (+ `attr_base_rows.rs`, `attributes_matrix.rs`);
   the empty loot-table FILE already pinned by `edge_loot2_rows.rs`
   (`entities/wither`, `pools: &[]`); the WITHER-effect cadence persistence
   witness in `edge_persist_stock.rs` is a different surface (cow);
   `edge_spawn_summon.rs` covers wither_SKELETON only. None of these are
   repeated; this slice pins the RUNTIME drops and boss lifecycle.

## Source citations (all `unz/`, build of this copy)

| Fact | Source |
| --- | --- |
| Boss event PURPLE(5)/PROGRESS(0), darkenScreen=true | `world/entity/boss/wither/WitherBoss.java:87-89`; enums `world/BossEvent.java` |
| ADD on tracking; change-only broadcasts | `server/level/ServerBossEvent.java` `addPlayer/setProgress/setName`; `WitherBoss.java:372-375` |
| Wire layout (op 0..5, ADD fields, flags bits) | `network/protocol/game/ClientboundBossEventPacket.java:16-18,72-94,151-180` |
| Bar name `entity.minecraft.wither` | `Entity.java:3255-3263`; `EntityType.java:251-257,525-527` |
| Charge: 220 ticks, progress `1 - i/220`, heal 10/10 ticks | `WitherBoss.java:257-270` (`INVULNERABLE_TICKS=220` :70) |
| End-of-charge explosion 7.0F MOB + event 1023 | `WitherBoss.java:260-265`; `server/level/ServerLevel.java:1277-1317` (MOB → destroy iff mob_griefing) |
| `makeInvulnerable`: 220 ticks, progress 0.0, health 100 | `WitherBoss.java:362-366`; ONLY caller `world/level/block/WitherSkullBlock.java:68` (ritual) |
| Ritual pattern `"^^^"/"###"/"~#~"`, base tag soul_sand/soul_soil | `WitherSkullBlock.java:51-84`; `data/minecraft/tags/block/wither_summon_base_blocks.json` |
| Command execution between ticks (drain point) | `server/network/ServerGamePacketListenerImpl.java:1886-1895` (`server.execute`); `server/MinecraftServer.java:929-930` (`waitUntilNextTick` → `runAllTasks`) |
| Tick phase order: chunkSource (:386) BEFORE entities (:406) | `server/level/ServerLevel.java:386-387,406+` |
| Hurt gates (invuln, wither_immune_to, arrows when powered, friends) | `WitherBoss.java:458-492`; tags `data/minecraft/tags/damage_type/{bypasses_invulnerability,wither_immune_to,bypasses_armor}.json` |
| `/damage` semantics + invulnerable reply | `server/commands/DamageCommand.java` |
| destroyBlocksTick=20 → box destruction (mob_griefing) | `WitherBoss.java:478-480,326-348`; `GameRules.java:56` (default true); block tag `wither_immune_to` = wither_rose only |
| Skull: 8.0F witherSkull, WITHER amp1 200t (NORMAL), impact explode 1.0F | `world/entity/projectile/hurtingprojectile/WitherSkull.java:58-107`; `MobEffectInstance.java:52-59` (3-arg → flags 14) |
| Head geometry (centre y+3.0, sides ±1.3 y+2.2) | `WitherBoss.java:383-409`; volley cadence `RangedAttackGoal.java` (40/40) + `WitherBoss.java:277-318` |
| `addEffect` unconditionally false; canBeAffected(WITHER)=false | `WitherBoss.java:515-517,562-564` |
| Nether star: custom drop, offset 0, extended lifetime | `WitherBoss.java:495-503`; `Entity.java:2422-2424`; `ItemEntity.java:45,109-110,443-445` |
| XP 50 → orbs 37/7/3/3; player-credit gate (memory 100) | `WitherBoss.java:92`; `Mob.java:346-367`; `LivingEntity.java:1480-1484,1663-1668`; `ExperienceOrb.java:33,97-99,206-220,244-246,357-359` |
| checkDespawn: notInPeaceful → peaceful discard | `WitherBoss.java:506-512`; `EntityTypes.java:344` |
| Attributes (300/0.6/4/40) — ALREADY PINNED elsewhere | `WitherBoss.java:519-521` (see dedup) |

## Scenario table

Dual! pattern: one SmolMC `#[tokio::test(start_paused = true)]` + one ignored
stock witness per scenario, identical bodies.

| Scenario (SmolMC name / `stock_` witness) | Behaviour | SmolMC (Gate-2 v10) | Stock (Gate-3 v10) |
| --- | --- | --- | --- |
| `wither_summon_adds_purple_progress_bar` | summon ADD: name/1.0/5/0/flags 1; no other bar traffic | FAILED — W1 mask | **ok** |
| `wither_ritual_charge_progress_ramp_exact` | placement ritual → ADD(0.0) + 220 rows k/220 at P+k exact; nothing after the charge | FAILED — W2-at-placement | **ok** |
| `wither_bar_removed_on_death` | death EntityEvent 3 → REMOVE with bar UUID; no traffic after | FAILED — W1 mask | **ok** |
| `wither_charge_invulnerable_then_explodes` | mid-charge `/damage` → `commands.damage.invulnerable` (bare-string reply form); charge-end Explode r=7.0 + ≥3 destruction drops; post-charge `/damage` success + 290/300 row | FAILED — W2-at-placement | **ok** |
| `wither_charge_end_explosion_damages_a_nearby_player` | survival player ~3 blocks: DamageEvent (cause/direct = Wither) at charge-end ±2, co-occurring with the Explode packet; V-resistance survival precondition | FAILED — W2-at-placement | **ok** |
| `wither_skull_volley_hits_player_with_wither_effect` | skull AddEntity at reconstructed head geometry; player DamageEvent `wither_skull`; WITHER (amp 1, dur 200, flags 14); removable | FAILED — W1 mask | **ok** |
| `wither_powered_ignores_player_arrows` | frozen powered Wither A rejects a player-fired arrow (no DamageEvent, no health row); unpowered control B takes it (DamageEvent + health row) | FAILED — W1 mask | **ok** |
| `wither_cannot_be_affected_by_any_effect` | both wither gives reply `commands.effect.give.failed`; zero effect packets for the Wither; player control rows present | FAILED — W1 mask | **ok** |
| `wither_hurt_triggers_block_destruction` | hurt → ≥3 cobblestone-drop ItemEntities (stone-block loot; mobGriefing pinned) | FAILED — W1 mask | **ok** |
| `wither_death_drops_nether_star_at_its_position` | exactly one ItemEntity = 1× nether_star at the Wither position (empty loot table) | FAILED — W1 mask | **ok** |
| `wither_death_splits_50_xp_into_four_orbs` | player-credited kill: 4 orbs {37,7,3,3} + star; console kill: 0 orbs, star present | FAILED — W1 mask | **ok** |

Gate-2 v10 log: local log/artifact (`gate2_smolmc_v10.log`) — `0 passed; 11 failed; 11 ignored` (rc 101); 8× W1 `commands.summon.failed` + 3× W2-at-placement. Gate-3 v10 log: local log/artifact (`gate3_stock_v10.log`) — **`11 passed; 0 failed` (rc 0, 279 s, 2 threads)** on the final bytes.
Earlier runs: v1 0/10 (root-cause table below), v2 5/10, v3-v7 7/7 (pre-validator), v8 8/11 (ritual geometry bug), v9 9/11 (C1 reply form + C1b fatality/type-id), v10 11/11.

## Gate-3 v1 root-causes and authoring fixes (all from `unz/`; no weakening)

Gate-3 run 1 (local log/artifact (`gate3_stock.log`), 10/10 failed, rc 101,
124 s) — every failure root-caused and fixed in the test bodies:

| # | Symptom | Root cause (source) | Fix |
| --- | --- | --- | --- |
| 1 | ritual: no Wither AddEntity (3 tests) | harness stock world difficulty unknown; `WitherSkullBlock.checkSpawn` :55 requires `difficulty != PEACEFUL` | `wither_setup` now pins difficulty NORMAL on stock (see exclusion E1 below — the ritual scenarios were ultimately removed for a deeper reason) |
| 2 | `wither boss-bar ADD` not seen (B1/B3) | pairing sends AddEntity AND the ADD in the same tick (`ServerEntity.java:328` `startSeenByPlayer` rides the tracking pass); the fresh mark taken AFTER `summon_wither` returned missed it | marks moved BEFORE the summon |
| 3 | skull geometry mismatch | the Wither flies several blocks in tens of ticks (hover + target approach, `WitherBoss.aiStep` :163-190); fixed spawn-position candidates were stale | reconstruct the Wither position at the skull tick from cumulative `MoveEntity` deltas (`VecDeltaCodec.java:12,20-22`, scale 4096) + 9-point rotation-agnostic head ring, tolerance 2.5 |
| 4 | `/effect give <wither>` replied `commands.effect.give.failed` | `EffectCommands.java:29,86,90`: the command TRACKS `addEffect`'s boolean — false → FAILED reply (the reply IS the immunity observable; my doc assumed a success reply) | expect `commands.effect.give.failed` for both wither gives; player control keeps the success keys. Wire-form observation: the failure reply decodes as a BARE STRING component (`translate_key() == None`, `plain()` = the key) while success replies are translatable compounds — `cmd_reply_either` accepts both forms |
| 5 | 0 destroyed stones | Wither drift (wander goal) moved the ±1 destruction box off the 6-stone cluster; gate-3 v2 still showed 0 with the 12-stone cluster → the world's `mob_griefing` state was not verifiable from the dump | explicit `gamerule mob_griefing true` precondition + a second decode-independent observable (≥3 ItemEntity drop AddEntities — `destroyBlock(pos, true, ...)` drops, `WitherBoss.java:340`) |
| 6 | `kill <uuid>` console timeout (L1 cleanup) | killing an ALREADY-DEAD wither answers "No entity was found", not "Killed" | removed the dead-entity cleanup call |
| 7 | orb multiset `[3,3,3,3,7,7,37,37]` | each orb's DATA_VALUE INT arrived twice (initial sync + re-sync); identical values | assert one DISTINCT value per orb, then the multiset `[3,3,7,37]` |

## Stock-unreachable exclusion E1: the three-skull ritual charge phase

Gate-3 run 2 (`gate3_stock_v2.log`, 5 passed / 5 failed): the three
ritual-based scenarios (charge-progress ramp, charge invulnerability +
end-of-charge explosion, explosion player-DamageEvent) STILL saw no Wither
spawn despite difficulty NORMAL and all 7 `setblock`s succeeding. Root
cause from source: `WitherSkullBlock.checkSpawn` is called ONLY from
`setPlacedBy` (`WitherSkullBlock.java:39`) — the item-placement path. The
`setblock`/`fill` commands place blocks through `setBlock` WITHOUT a
placer, so `setPlacedBy` never runs and the ritual never triggers; the
hand-placement path needs an item-use/aiming API the harness does not
expose (verified: no placement/interaction API in `harness/mod.rs` /
`harness/stock.rs`). `/summon minecraft:wither` cannot charge either:
`makeInvulnerable`'s only production caller is `WitherSkullBlock.java:68`.

SUPERSEDED (validator refutation verified): the placement path IS reachable — `BlockItem.useOn:45` → `place:57` → `setPlacedBy:85`, and the harness carries `ServerboundUseItemOnPacket` (`packets.rs:2173-2192`). The trio was RESTORED via `ritual_wither_placed` (setblock pedestal+arms, equip 3 skulls, 3× `use_item_on` on the arm tops). Original E1 text below (historical):

EXCLUDED from the stock runs (same class as the blue-wither exclusion,
accepted by the coordinator): the 220-tick spawn charge — invulnerability
gate (`WitherBoss.java:462-463`), progress ramp `1 − i/220` (i = 219..0,
:258-259), end-of-charge explosion 7.0F MOB (:261) and its player
DamageEvent leg. The contracts remain recorded here for a future
placement-capable harness; the scenario bodies were removed (a permanently
unrunnable red would only add noise). The `commands.damage.invulnerable`
reply key stays documented (`DamageCommand.java` + the
`bypasses_invulnerability` tag = out_of_world/generic_kill only).

Gate-3 run 3: local log/artifact (`gate3_stock_v3.log`) (results recorded in
the scenario table below once complete).

## Defect groups + setup-mask catalog (SmolMC side)

| ID | Class | Tests | Observed | Vanilla expectation (source) |
| --- | --- | --- | --- | --- |
| W1 | MISSING | all 7 summon-based scenarios | `/summon minecraft:wither` replies `commands.summon.failed` (no Wither `MobKind`) | `EntityTypes.java:344` registers the Wither as a summonable boss |
| W2 | MISSING | the 3 restored ritual scenarios | SmolMC accepts the ENTIRE placement ritual — soul-sand `setblock`s, skull equip (`fixture_inventory`), and all three `use_item_on` skull placements are ACKed (`BlockChangedAck` seq 1-3) — yet the y=66 `BlockUpdate`s carry state 0 (air): SmolMC acks without materializing the skull blocks, and never spawns a Wither (no `checkSpawn` equivalent) | `WitherSkullBlock.java:51-84`: the third skull's `setPlacedBy` spawns the charged Wither |

No DISCREPANCY/POLICY classes on the SmolMC side: the surface is absent, not
wrong. Stock results (Gate-3) will classify any stock-side behaviour.

## Mutation status

**Compile-warning claim (corrected per validator)**: the slice's files
produce ZERO warnings; the ONE warning visible in the crate logs
(`edge_raid_bottle.rs:362`, unused variable `a`) belongs to the raid
slice and pre-exists this work.

**M1 EXECUTED — KILL confirmed** (2026-12-15): throwaway sub-copy
(`rsync` of the authoring copy, shared target dir, own lock), mutant =
`COLOR_PURPLE: i32 = 5 → 4` in the support constant; target test =
`stock_wither_summon_adds_purple_progress_bar` (the only leg asserting the
color); result: **FAILED** — `assertion left == right failed: ADD color
PURPLE (5): left: Some(5), right: Some(4)` (log
local log/artifact (`mutation_M1.log`), rc 101). Companion control: the
UNMUTATED test PASSED in Gate-3 v7 (same body, same server). Sub-copy
removed; original staging hashes re-verified (`shasum -c` OK) and re-staged.

M2 (charge-ramp denominator, `charge_progress` divisor 220.0 → 219.0) EXECUTED
after the trio restoration (the re-audit flagged the ramp denominator as the
meaningful kill class): mutant built in the isolated copy (BUILD_RC=0), target
`stock_wither_ritual_charge_progress_ramp_exact` FAILED (mutant-specific; full
signature in local log/artifact (`mutation_M2_target_full.log`)), companion
`stock_wither_summon_adds_purple_progress_bar` PASSED (14.25s — it does not use
`charge_progress`). Source reverted and hash-verified (`25f7a2cc…` == manifest).
Logs: local log/artifact (`mutation_M2.log`) (witness rerun; the TARGET_RC=0 line
there is a pipeline-tail artifact — the FAILED result line is the evidence).

## Open questions

1. None blocking. The ADD-vs-first-charge-tick ordering fork was resolved
   from source (commands drain between ticks; chunkSource phase precedes the
   entity phase → ADD carries 0.0, first row on the ADD tick) — moot after
   E1 removed the ramp scenario, but the chain stands for any future
   placement-capable harness.
2. Peaceful-discard branch (`WitherBoss.checkDespawn` :506-508 +
   `.notInPeaceful()` at `EntityTypes.java:344`): UNCOVERED — no witness
   here. Rationale (narrowed per validator): spawn suppression
   (`notInPeaceful` → no NATURAL spawns) is a different mechanism from the
   per-entity `checkDespawn` discard of an ALREADY-spawned Wither; the raid
   slice's peaceful-stop covers raid state-machine stop, not mob discard.
   A peaceful-leg witness (summon → `difficulty peaceful` → discard
   RemoveEntities) is the obvious next row; not written in this budget.
3. **INFRA (for the suite owner)**: the harness client event log carried
   ZERO `BlockUpdate` packets for the 12 server-side block destructions in
   the C4 window (same window shows the 12 drop `AddEntity`s; command-path
   `setblock` BlockUpdates decode fine elsewhere, e.g. the ritual soul-sand
   rows). Either server-side block-changed packets for these positions are
   not delivered/decoded, or air-state updates are filtered. The C4 contract
   therefore rests on the drop stacks (cobblestone, `stone.json` loot).
4. Blue-wither (powered) arrow immunity: COVERED by
   `wither_powered_ignores_player_arrows` (validator refutation verified:
   `out::use_item` + `player_action(RELEASE_USE_ITEM)` exist; the combat
   slice fires with them). Source note recorded in the scenario: a wither
   SKULL is NOT covered by the gate (`AbstractHurtingProjectile extends
   Projectile`, `:21` — the gate checks `AbstractArrow`/`WindCharge`,
   `WitherBoss.java:469`).
5. **Damage-type id discrepancy (INFRA, for the suite owner)**: the C1b
   charge-end explosion DamageEvent arrived with wire `source_type = 35`
   while the client synced-registry lookup of `minecraft:explosion` yields
   9 (the combat slice indexes its own generated table instead). The
   scenario attributes via cause/direct ENTITY ids (exact); the mapping
   itself needs verification where the combat slice lives.
