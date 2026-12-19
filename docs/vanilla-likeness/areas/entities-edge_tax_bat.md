# Area: `entities` — bat slice (`edge_tax_bat_*`, mask ENT-edge_bat-01)

Status: **AWAITING VALIDATION** (author slice; parent integrates alone).
Base: `8029d64` (assigned); copy `/tmp/vl-work/ent-bat`; staging
`.agent-state/agent/runs/bat-gates/`.

## Reachability — the uniform setup mask

The bat is NOT in the SmolMC roster (`replication/mobs.rs` `MobKind` — no
`Bat` entry; `/summon bat` → `commands.summon.failed`,
`commands/handlers.rs:1225`/`:1350`; the control API refuses too). Every row
is a stock-only witness + the uniform mask `require_bat_surface`
(ENT-edge_bat-01). Contrast note: the bat IS peaceful-allowed
(`EntityTypes.java:169` builder chain never calls `.notInPeaceful()`;
`EntityType.java:528` `Builder.of` defaults `allowedInPeaceful = true`;
`:657-660` is the opt-out) — the refusal is purely roster-based.

## Wire-index inventory (probe-gated, Q1 ruling)

Re-derived from `defineId` DECLARATION order: Entity 0-7
(`Entity.java:257/:265-271`), LivingEntity 8-14 (`LivingEntity.java:184-190`;
HEALTH 9 FLOAT default 1.0F `:331`), Mob 15 MOB_FLAGS (`Mob.java:103/:310`,
NoAI bit 0 `:104`). `AmbientCreature extends Mob` (`ambient/AmbientCreature.java`
— the whole class defines NO synched data; the bat does NOT pass through
AgeableMob/Animal) → **Bat DATA_ID_FLAGS = 16**, BYTE, default 0
(`Bat.java:35/:59`; FLAG_RESTING bit 0 `:36`). DATA_ID_FLAGS is a BYTE
accessor — every 16-value is `MetaValue::Byte`, never `Bool`.

Probe evidence (stock, threads=1): round-1 4/4 RED → re-derivation (below);
round-2 **4/4 GREEN** (`probe-nt58l5n0`); punch-order probe **GREEN**
(`probe-teoz5b2a`). Archived:
`.agent-state/agent/runs/bat-gates/witnesses/probe-round{1,1b,2}-*`,
`probe-punch-order-round3.log`.

## D-ledger (probe-red / stock-evidence re-derivations)

- **B-D1 (spawn rest)** — round-1 probe-red: `SummonCommand` ALWAYS loads
  through `loadEntityRecursive` with a copied tag (no-NBT overloads pass
  `new CompoundTag()` — `SummonCommand.java:42/:44`), so
  `readAdditionalSaveData` (`Bat.java:211-214`) runs for EVERY summon and
  `set(DATA_ID_FLAGS, getByteOr("BatFlags", 0))` OVERWRITES the ctor's
  `setResting(true)` (`Bat.java:45-47`). **Absent/`0b` BatFlags = AWAKE at
  spawn; ONLY `BatFlags:1b` rests.** The memo's "absent = resting 1" (B-L2)
  is FALSE.
- **B-D2 (row shape)** — the pairing snapshot carries NON-DEFAULT values
  only (`ServerEntity.java:97` `getNonDefaultValues`; `:331-341`
  `sendPairingData` does NOT clear dirty); the first `sendChanges` re-sends
  every still-dirty index via `packDirty` (`:410-417`) — including values
  EQUAL to the default. Health 6.0 pairs TWICE (pairing + dirty resend —
  the `edge_phys_support::healths` law).
- **B-D3 (tick order)** — an entity added between ticks first ticks the
  NEXT tick (round-2 stock trace: pairing + resend t75, wake 1025 + the
  16→0 transition BOTH t76; `ServerLevel.tick` chunkMap phase precedes the
  entities phase, `ServerLevel.java:28-29/:406+`).
- **B-D4 (punch ordering — the open design item, RESOLVED)** — probe
  `probe-teoz5b2a` GREEN: the attack packet is processed BEFORE the bat's
  first entity tick → `hurtServer` (`Bat.java:197-208`) wakes the bat
  (NO 1025 there) → the first tick sees an awake bat → the flight branch
  (`Bat.java:156-180`) → **ZERO 1025 on a punch-wake**; idx-16 [1,1,0],
  health 6.0→5.0, one DamageEvent (player_attack, cause = direct =
  player).
- **B-D5 (sound exclusivity — stock-evidence discovery)** —
  `LivingEntity.hurt:1330-1342`: the hurt and death sounds are MUTUALLY
  EXCLUSIVE — the `isDeadOrDying` branch plays ONLY `makeSound(getDeathSound())`
  (`Bat.java:82-85` → BAT_DEATH); `playHurtSound` (`:1340-1341`) runs ONLY
  on the non-lethal `tookFullDamage` branch. Round-1 gate-3 trace confirmed:
  the one-hit sword kill carried sound 148 = `entity.bat.death`
  (`sound_event` registry: ambient 147 / death 148 / hurt 149), hurt 149
  ABSENT. The sword scene asserts death-present + hurt-ZERO; the punch
  scene (non-lethal) asserts hurt-present. Pitch law both:
  `getVoicePitch()` × 0.95 (`Bat.java:67-70`) over the adult band (0.8, 1.2)
  (`LivingEntity.java:2457-2459`) → [0.76, 1.14] (observed 1.0911696).

## Exclusions (mechanism wording)

- **B5 FLAP** — NOT wire-observable: `ClientboundGameEventPacket.write`
  sends the packet **Type** enum (fixed ids 0-13,
  `ClientboundGameEventPacket.java:13-26`), NOT the game_event registry id
  (`ids.rs` "flap" index 24 is the registry id); `GameEvent.FLAP` reaches
  only the `GameEventDispatcher` listeners (sculk/vibration —
  `VibrationSystem.java:42`) + debug renderers; NO packet path.
  `Entity.processFlappingMovement` (`Entity.java:1113-1121`) has no wire
  contract to assert.
- **B8 fall immunity** — `Bat.checkFallDamage` is EMPTY (`Bat.java:189-190`)
  — traced, but NO reachable deterministic witness: an awake bat's flight
  steering (`Bat.java:157-176` — target y ∈ [y−2, y+3], vertical steering
  toward ±0.7, ×0.6 damping `:124`) makes sustained descent RNG-bound
  (stock trace: −0.9 blocks over 60 ticks, net drift UP); a NoAI bat has NO
  gravity (the travel step — incl. gravity — is gated by `isEffectiveAi`,
  `LivingEntity.java:3317`); a resting bat is y-locked (`Bat.java:120-122`).
  No wire-observable fall vector exists for a bat → excluded (anti-deferral:
  traced + unreachable).
- **B9 ambient cadence** — the ambient roll `nextInt(1000) <
  ambientSoundTime++` (`Mob.java:327-330`, interval 80 `:313-315`, reset
  `:341-343`) is server-side RNG with no pre-state; a bounded-window
  assertion carries ~0.99^N per-tick flake probability with no derivable
  exact tick. The resting suppression (`Bat.java:73-75` returns null while
  resting) is covered indirectly by the resting scenes (no ambient sound
  while resting).

## Witnesses (10 stock + 1 self-check)

| witness | laws |
|---|---|
| `probe::stock_bat_probe_open_air_plain` | B-D1 awake-at-spawn (single dirty-resend Byte(0), zero 1025) |
| `probe::stock_bat_probe_open_air_1b` | 1b wake [1,1,0] + 1025@T+1 (B-D2/B-D3) |
| `probe::stock_bat_probe_ceiling_held` | conductor + far player → resting held [1,1] |
| `probe::stock_bat_probe_noai_frozen` | idx-15 Byte(1) + frozen resting |
| `probe2::stock_bat_probe_punch_order` | B-D4 packet-first ordering (zero 1025) |
| `state::stock_bat_state_spawn_ladder` | plain/1b/0b ladder + global one-1025 + health 6.0 ×2 |
| `state::stock_bat_state_ceiling_held_and_noai` | ceiling-hold + NoAI freeze pair |
| `state::stock_bat_state_peaceful_allowed` | peaceful gating contrast (summon succeeds + wake law) |
| `combat::stock_bat_combat_punch_wake` | B4 punch-wake + hurt sound + invuln negative |
| `combat::stock_bat_combat_sword_kill_no_drops` | B7 zero-orbs/zero-loot + death sound + hurt exclusion |
| `support::edge_tax_bat_support_self_check` | index-chain arithmetic, flag bits, health ladder, pitch band (pure; BOTH backends) |

## Gates (final bytes)

- Gate-1 compile + rustfmt (1.99.1, `--edition 2024`) + self-check: GREEN.
- Gate-3 stock full family threads=1: **10/10 GREEN** — `shard-rncwgomj`
  (round-1 `shard-534b4i9j` 9/11 → sound-exclusivity re-derivation + B8
  exclusion).
- Gate-2 smolmc LAST: **rc=101 — 10 uniform ENT-edge_bat-01 mask reds +
  self-check green** — `shard-jh4oet7g`.
- Gate-4 mutations (≥4, all KILLED, sources restored + hash-verified):
  M1 index 16→17 (`mutation-jruo0bzc`, control probe ceiling-held —
  local-const invariant); M2 1025-count 1→2 (`mutation-tmbi6qxj`, control
  probe NoAI); M3 punch health 5.0→4.0 (`mutation-gva3cjlz`, control
  ceiling scene); M4 hurt-exclusion inversion (`mutation-m48_dsww`,
  control punch scene). Anchor rejection recorded: the pitch-band upper
  bound (1.14→1.00) was REJECTED as a mutation anchor — the pitch draw is
  uniform-RNG (P(pitch < 1.00) ≈ 63% → only ~37% kill probability).

## Open items

- None blocking. The B8 exclusion is the only traced-law gap; a future
  wire-observable fall vector (e.g. a fall-distance sync) would re-open it.
## Coordinator fold appendix (gate-1 ACCEPT_WITH_RESIDUALS, 2026-12-19)
- R1 (validator): the 5 probe scenes (edge_tax_bat_probe.rs / probe2.rs)
  are STRICT SUBSETS of the shipped law rows — they ship intentionally as
  Q1 probe-gating LINEAGE WITNESSES (executable evidence of the index-chain
  gating), not as new-branch coverage. Flagged per validator recommendation.
- R2: LivingEntity cooldown citation corrected :1301-1307 → :1293-1296
  (comments/panic text only); handlers.rs refusal citations refreshed to
  integration-main :1225/:1350 (mask text is comment-adjacent; mask ID
  unchanged). Comment/doc-text-only diff; rustfmt clean; self-check green;
  gate-2 reproduction on integrated bytes is the byte-level proof.
- R3: area doc relocated from docs/vanilla_likeness/ (underscore) to the
  repo convention docs/vanilla-likeness/ (hyphen).
- R4: REPORT.txt anchor-rejection figure corrected ~37% → ~27% (validator
  triangular-tail derivation; conclusion unchanged).
