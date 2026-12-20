# Entities edge cases: REMAINDER cluster — mannequin, cushion, OminousItemSpawner, HappyGhast

Module: `crates/sessions/src/vanilla_likeness/entities/edge_tax_{remn_support,omin,decor_mann,decor_cush,happyghast}.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_omin`
(and the same for `edge_tax_decor_mann`, `edge_tax_decor_cush`,
`edge_tax_happyghast`; stock witnesses:
`VL_REFERENCE_ROOT=<repo> ... -- --ignored --test-threads=1` — every row is
an exact-tick witness, so ONE stock thread per AGENT_DEBRIEF).
Status of every test: **awaiting independent validation** (mask reds on the
SmolMC side are EXPECTED — `ENT-edge_remn-01`).

| File | Content |
| --- | --- |
| `edge_tax_remn_support.rs` | uniform setup mask `require_remn_surface` (ENT-edge_remn-01), the probe-gated wire-index inventory (Entity 0-7 / LivingEntity 8-14 / Mob 15 / AgeableMob 16-17 chains + the four families' own accessors), row readers (`meta_rows`/`bool_rows`/`int_rows`/`byte_rows`/`float_rows`/`pose_rows`/`sounds_named`), the D-ledger (R-D1..R-D4), the exclusion mechanism wording, and the pure self-check |
| `edge_tax_omin.rs` | O1 bare first-tick kill (N=0 → RemoveEntities T+1, zero sound/item/3021/idx-8), O2 NBT timing law (N=100 → sound exactly T+64 at the block pos, item + 3021 data 1 + kill exactly T+100, idx-8 Stack pairs at T), O3 boundary matrix (N=37/36/1 twins — equality-vs-`>=` split + the unreachable-target negative), O5 attack invulnerability (`hurtServer` final false + a mannequin twin positive control) |
| `edge_tax_decor_mann.rs` | M1 bare pairing (idx-9 Float(20.0) ctor health init + idx-16 Byte(127) ALL_LAYERS; idx 6/15/17/18/19 never pair), M2 NBT re-pairing matrix (hand LEFT / hidden_layers 61 / immovable / pose crouching + the invalid-pose `orElse(STANDING)` negative), M3 description law (custom → `OptText(Some)`; `hide_description` → `OptText(None)`; the read-order funnel), M4 sword-kill (7.0/hit → 3 landed hits; health ladder 20→13→6; ZERO orbs — NOT a Mob; ZERO items — `mannequin.json` empty pools; 2× `entity.generic.hurt` + 1× `entity.generic.death`) |
| `edge_tax_decor_cush.rs` | Cu1 color pairing (red pairs idx-8 Int(14) DOUBLY per R-D6; bare WHITE never pairs), Cu2 sit/sneak/dismount trio (interact mounts → SIT + SetPassengers; sneak interact → PASS; shift dismount → GET_UP + cleared set — R-D2), Cu4 attack-break (`hurtOrSimulate(playerAttack, 0.0F)` → ZERO DamageEvents; `red_cushion` drop = `Items.CUSHION.pick(color)` + CUSTOM_NAME ONLY, NO cushion/color component — R-D7; CUSHION_BREAK; 10 block particles of red wool), Cu5 airborne 101-tick check (post-increment — removal EXACTLY at T+101 with the discard drop) |
| `edge_tax_happyghast.rs` | HG1 STAYS_STILL flip (R-D1 — the mount does NOT flip; the flip rides the `removePassenger` leg: position-sync packet + idx-19 true + GOGGLES_UP), HG2 the tickCount-60 drain gate (isolated NBT `still_timeout:10` scene, player 20 away — exact idx-19 rows `[(t,true),(t,true),(t+70,false)]`: R-D6 double spawn pairing + persists-leg + 10 drains; R-D8/R-D9 in the D-ledger), HG3 harness equip→ride→sneak-gate (Cb::Equipment BODY wire byte 6; second interact rides; sneak interact → PASS) |

## Reachability — the uniform setup mask (ENT-edge_remn-01)

At base `def36a5` SmolMC has NO surface for any of the four families: the
`MobKind` roster is **39 kinds** (`replication/mobs.rs`; `from_name` :175)
and contains none of them; `/summon <family>` replies
`commands.summon.failed` (`commands/handlers.rs:1505-1506` — the `from_name`
refusal; `:1377` — the post-world `finish_summon` failure), and the control
API refuses too (`spawn_mob_inner` → `InvalidRequest`, `lib.rs:1546`).
The generic `summoned()` projectile path (`handlers.rs:1284`, 15 projectiles)
reaches none of them. Moving-target ruling: the roster count is refreshed at
INTEGRATION, never mid-flight. Every row is a stock-only witness + the mask.

## Harness patch (DISCLOSED — copy-only; parent adjudicates inclusion)

`entities-edge_tax_remn-harness.patch` adds THREE decode arms to
`harness/packets.rs` (villager `VILLAGER_DATA` precedent):

1. `HUMANOID_ARM` → `MetaValue::Int(varint)` (`HumanoidArm.java:18` idMapper,
   LEFT=0/RIGHT=1) — needed by the mannequin idx-15 rows.
2. `RESOLVABLE_PROFILE` → consume-exact `either(GAME_PROFILE, Partial)` +
   `PlayerSkin.Patch` layout, exposed as a canonical marker string
   (`ResolvableProfile.java:33`; `ByteBufCodecs.java:601-609/:265`;
   `PlayerSkin.java:28`) — DEFENSIVE infrastructure: no shipped row pairs
idx-17 (M1 asserts it NEVER pairs); the arm is source-verified but
execution-unverified — a future profile-pairing row would be its first
execution probe (validator F-1 fold).
3. `cushion/color` → `Component::VarInt` (`DataComponents.java:480-482`
   networkSynchronized DyeColor.STREAM_CODEC) — needed by the cushion drop
   rows.

SmolMC-side rows do NOT depend on the patch (they are masked); the STOCK
WITNESSES DO.

## D-ledger corrections carried into this slice

- **R-D1 (STAYS_STILL flip = `removePassenger` leg ONLY)**: the scout memo's
  "mount → STAYS_STILL true" is WRONG. `addPassenger` (`HappyGhast.java:305-319`)
  with a RIDING player runs `scanPlayerAboveGhast()` → the player's root
  vehicle IS the ghast → false → `setServerStillTimeout(0)` → STAYS_STILL
  stays FALSE (0→0 emits no position sync, no meta change). The 0→>0 flip
  (position-sync packet `:94-95` + STAYS_STILL true `:502`) rides the
  `removePassenger` leg (`:322-333` → `setServerStillTimeout(10)` `:325`).
- **R-D2 (OQ-2 RESOLVED — voluntary dismount IS server-side)**:
  `Player.rideTick` (`Player.java:436-443`) stops riding while
  `isShiftKeyDown` (set by `ServerboundPlayerInputPacket`,
  `ServerGamePacketListenerImpl.java:440`; ALSO by the interact packet's own
  flag, `:2133`). The harness driver is `out::player_input(32)` (shift bit 5);
  no command path needed.
- **R-D3 (100-tick check = the 101ST server tick)**:
  `BlockAttachedEntity.tick` (`:48`) is a post-increment compare on a 0-based
  field; an entity added between ticks first ticks the NEXT tick (B-D3).
- **R-D4 (ominous timing)**: `tickCount = 1` on the FIRST server tick
  (`Entity.commonTick:552`); the about-to-spawn sound fires on EXACT equality
  `tickCount == N-36` (`OminousItemSpawner.java:62`); item+kill on
  `tickCount >= N` (`:66`). Bare summon (N=0): first-tick kill, ZERO sound.
- **R-D5 (block-sound wire positions — probe-red)**: the `playSound(null,
  BlockPos, ...)` path converts to the block CENTER (`Level.java:364-365`)
  and `ClientboundSoundPacket` writes `(int)(center * 8.0)`
  (`ClientboundSoundPacket.java:27-29`) — the harness `Cb::Sound.pos` of a
  BLOCK sound is `block*8+4` per axis, NOT the block coords. Entity sounds
  ride `Cb::SoundEntity` (entity id). Also: sound delivery is range-gated
  (~16 blocks, `PlayerList.broadcast`) — emitters farther away are never
  seen (this bit the first ominous boundary run).
- **R-D6 (initial DOUBLE pairing — probe-red)**: a non-default synched
  scalar at spawn pairs TWICE at T — the AddEntity initial bundle plus one
  ServerEntity dirty resend (the bat B4 `[1,1,0]` law generalized; observed
  on mannequin idx-9/16/19, cushion idx-8, ghast idx-19 via NBT
  `still_timeout`). Assertions must expect the doubled sequence. Also
  `setHealth` clamps to `[0, max]` (`LivingEntity.java:1241-1243`) — a
  lethal hit syncs 0.0, never a negative.
- **R-D7 (cushion drop stack — probe-red)**: `getCushionItemStackWithData`
  (`Cushion.java:304-309`) builds the drop as `Items.CUSHION.pick(color)`
  (the color RIDES THE ITEM ID → `red_cushion`) and sets `CUSTOM_NAME`
  ONLY — NO `cushion/color` component on the drop. A plain-string NBT
  custom name (`'"Comfy"'`) is a LITERAL text component — the quotes
  survive verbatim (no JSON re-parse).
- **R-D8 (ghast scan re-set — probe-red)**: `scanPlayerAboveGhast`
  (`HappyGhast.java:564-577`) detection box = ghast bb ±1 on x/z, y from
  maxY−ε to maxY+height/2; the happy ghast is 4×4×4
  (`EntityTypes.java:230` `sized(4.0F, 4.0F)`) with attach points at y+4
  ((0,4,1.7) etc.) — a dismounted player lands back ON the ghast head,
  inside the box → scan TRUE → the tick block re-sets
  `setServerStillTimeout(10)` EVERY tick (`:437-439`) → STAYS_STILL never
  drains (observed true through t+86). The drain law needs the player OUT
  of the box.
- **R-D9 (AddEntity delivery latency k — probe-red)**: an entity's
  tickCount is tied to the SUMMON-COMMAND EXECUTION tick (the entity ticks
  from execution+1 — B-D3), NOT the AddEntity delivery tick: the client may
  learn the entity k ticks later (k SCENE-VARIABLE: the mount scene k=7 —
  false at t+63; the isolated scene k=0 — false at EXACTLY t+70). Any
  absolute-tick assertion on a per-entity tickCount law must anchor on an
  observable in the SAME tick as the law's clock, or use a scene shape
  where k=0 is verified.

## Exclusions (mechanism wording)

- **CatSpawner (whole family)**: not an `EntityType` (`npc/CatSpawner.java:19`
  `CustomSpawner`; `MinecraftServer.java:448` overworld list) → no command
  path on either backend; natural-spawn only. The exclusion IS the
  deliverable.
- **Ocelot→cat conversion**: does not exist in 26.3 (no conversion code;
  Ocelot extends Animal, not TamableAnimal).
- **HappyGhast breeding**: `canFallInLove()=false` (`HappyGhast.java:249-251`)
  blocks the only food→love path; no other `setInLove` caller; no `/breed`
  command in 26.3 → `getBreedOffspring` dead server-side.
- **HappyGhast continuousHeal** (`:469-484`): the heal's observable rides
generic entity-data health resends (DATA_HEALTH_ID idx-9 IS wire-synced —
M1 pairs it); the exclusion holds on the 600/20-tick weather-gated cadence
(validator F-2 fold).
- **HappyGhast ambient cadence (HG5)**: the ambient roll
  `random.nextInt(1000) < ambientSoundTime++` (`Mob.java:327`) is server-side
  RNG with no pre-state → a bounded window carries an unbounded flake tail
  (the bat B9 mechanism). Identity-only at best → EXCLUDED.
- **OminousItemSpawner client particles** (`tickClient:73-78`): client-side.
- **ENTITY_PLACE game event** (`OminousItemSpawner.java:100`): NOT
  wire-observable — `ClientboundGameEventPacket` sends the packet **Type**
  enum (0-13), not the registry id (the bat B5 mechanism). The
  `levelEvent(3021, …)` IS observable (asserted in O2).
- **Mannequin immovable/effective-AI gates** (`Mannequin.java:122-130`): no
  wire observable (no AI to suppress).
- **Cushion tails (Cu6 fire / Cu7 lightning) + HG4 5th-passenger cap +
  O4 projectile dispense**: not authored in this lane (tails; the mechanism
  is cited in the support header).

## STATUS

Gates pending at authoring time: gate-1 compile ✓ (clean, warnings
pre-existing); rustfmt/self-check/probe-gates/stock/shard/mutations — see
`.agent-state/agent/runs/remn-gates/REPORT.txt` for the bounded status.
