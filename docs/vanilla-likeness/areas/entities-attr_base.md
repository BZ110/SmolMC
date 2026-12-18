# H3 attribute system (`attr_base_*` / `attr_ops_*`)

Module: `crates/sessions/src/vanilla_likeness/entities/attr_base_*.rs`,
`attr_ops_*.rs` (+ generated `attr_base_rows.rs`).
Derive script: `scripts/vanilla_likeness/attr_base_derive.py` (idempotent;
re-running reproduces byte-identical `attr_base_rows.rs`).
Run (SmolMC side): `CARGO_TARGET_DIR=$PWD/target/vl-check VL_REFERENCE_ROOT=<repo>
scripts/vanilla_likeness/test.sh vanilla_likeness::entities::attr_`
Run (stock witnesses): same filter `-- --ignored --test-threads=2`.
Status of every test: **gate-1 validated — ACCEPT_WITH_RESIDUALS (automated review, 2026-12-11; cycle-1 REJECT B-1 → cycle-2 fix → delta re-audit blocking EMPTY). Integrated in `3782afe`; polish folded in the follow-up commit (comment/doc-only, targeted hunk re-audit FOLD-BLOCKED→B-1' fixed→folded). Four-gate record: gate-1 source ACCEPT; gate-2 integrated-tree slice 1/14/39 rc=101 == run-#5 (uniform 9×ATTR-01+5×ATTR-02); gate-3 stock #5 39/39 exit=0 + targeted re-runs; gate-4 mutations 6/6 cumulative incl. M5/M6 attribution verified. Flake note: first entities run showed one latent parallel-scheduling flake in the pre-existing lifecycle::mob_death_drops… test (green isolated + authoritative re-run; 0 regressions) — follow-up recorded.**

This slice closes the SCOUT_INVENTORY **H3** gap explicitly excluded from
`edge_sync2` (see `entities-edge_sync2.md` "Not yet covered"): the per-type
base-attribute / `UpdateAttributes` initial-sync rows, the non-syncable
negatives, the modifier-operation ordering + clamp contract, and the
modifier id/uniqueness + transient/permanent contract.

## Source of truth (all paths relative to `unz/net/minecraft/`)

- `world/entity/ai/attributes/Attributes.java` — 40 registrations; exactly 8
  lack `setSyncable(true)`: `attack_damage` (:14), `attack_knockback` (:15),
  `follow_range` (:27), `knockback_resistance` (:31), `spawn_reinforcements`
  (:43), `tempt_range` (:47), `waypoint_transmit_range` (:49),
  `waypoint_receive_range` (:50).
- `world/entity/ai/attributes/AttributeMap.java` — `onAttributeModified`
  (:28-34) adds to `attributesToSync` only when `isClientSyncable()`;
  `getSyncableAttributes` (:44-48) filters the created instances;
  `getInstance` (:50-54) lazily creates instances from the supplier;
  `hasAttribute` (:56-58) falls back to the supplier (no creation);
  `resetBaseValue` (:142-153) restores the SUPPLIER base; `pack()` (:156-167)
  packs every created instance.
- `world/entity/ai/attributes/AttributeInstance.java` — `setBaseValue`
  (:47-52, raw, dirty only on change); `addModifier` (:77-86, duplicate id
  throws); `addOrUpdateTransientModifier` (:88-95, replaces by id);
  `addPermanentModifier(s)` (:101-121); `removeModifier` (:132-143, clears
  id from `modifierById` + operation map + `permanentModifiers`);
  `getValue`/`calculateValue` (:156-188: ADD_VALUE summed onto base →
  ADD_MULTIPLIED_BASE against the POST-ADD base → ADD_MULTIPLIED_TOTAL
  `result *= 1+amount` → `sanitizeValue`); `pack`/`apply` + `Packed.CODEC`
  (:207-232, permanent modifiers only; NBT `{id, base, modifiers[]}`).
- `world/entity/ai/attributes/RangedAttribute.java` — `sanitizeValue`
  (:31-34: NaN → min, else `Mth.clamp(value, min, max)`); constructor range
  validation (:13-21).
- `world/entity/ai/attributes/DefaultAttributes.java` — the `SUPPLIERS` map
  (one line in the decompile): **93 entries** (verified count of
  `.put(EntityTypes.X,` occurrences). The slice roster is **90** = 93 minus
  exactly three non-Mob entries, tracked here so the exclusion is explicit,
  not silent (validator R-6): `ARMOR_STAND` (`ArmorStand.createAttributes`),
  `MANNEQUIN` (`LivingEntity.createLivingAttributes`), `PLAYER`
  (`Player.createAttributes` — covered separately by the PLAYER_ATTRS rows +
  the player-form duals). Set-diff check: roster ∖ SUPPLIERS = ∅ and
  SUPPLIERS ∖ roster = {armor_stand, mannequin, player} (re-verified
  2026-12-11 against the generator output).
- Per-class chains: `LivingEntity.createLivingAttributes` (:335-337, 26
  attributes), `Mob.createMobAttributes` (:174-176, +FOLLOW_RANGE 16),
  `Monster.createMonsterAttributes` (:116-118, +ATTACK_DAMAGE default 2),
  `Animal.createAnimalAttributes` (:58-60, +TEMPT_RANGE 10),
  `Zombie.createAttributes` (:135-137), `AbstractSkeleton.createAttributes`
  (:96-98), `Creeper.createAttributes` (:79-81), `AbstractCow.createAttributes`
  (:59-61), `Pig.createAttributes` (:97-99), `Sheep.createAttributes`
  (:110-112), `Player.createAttributes` (:209-211), plus the 80 other chain
  roots resolved by the derive script (each row carries its `Class.method`
  provenance comment).
- Wire: `network/protocol/game/ClientboundUpdateAttributesPacket.java`
  (:22-37 varint id + (attribute id, double base, (identifier, double, op id)
  list); :61-64 snapshot codec).
- Send sites: `server/level/ServerEntity.java` `sendPairingData` (:331-352:
  bundle AddEntity + SetEntityData + UpdateAttributes(`getSyncableAttributes`)
  + SetEquipment), `sendDirtyEntityData` (:409-429:
  UpdateAttributes(`getAttributesToSync`), inside the `sendChanges` sync gate
  :147).
- Commands: `server/commands/AttributeCommand.java` — `get`/`base get|set|reset`
  /`modifier add <op>`/`modifier remove`/`modifier value get` (:48-76);
  failure lambdas reorder args (:35-44); `addModifier` pre-checks
  `hasModifier` and adds PERMANENT (:172-185); `removeModifier` (:187-198);
  success/failure feedback `sendSuccess(..., false)` reaches the console
  source (`MinecraftServer.acceptsSuccess` :1867-1869,
  `sendSystemMessage` → `LOGGER.info("System chat: {}", message.getString())`
  :1387-1389 → plain text, styles stripped).
- `server/commands/SummonCommand.java` (:50-83: with an NBT argument
  `finalize` is false → `finalizeSpawn` skipped; `loadEntityRecursive` runs
  ctor + `Entity.load` → `readAdditionalSaveData`).
- Materialisation for `{NoAI:1b,...}` summons (corrected 2026-12-11 after the
  first stock run falsified the initial trace — see Execution status):
  - `AttributeMap.getValue`/`getBaseValue` (:66-76) fall back to the supplier
    WITHOUT creating an instance; only `getInstance` (:50-54,
    computeIfAbsent) materialises. `LivingEntity.<init>` (:292)
    `setHealth(getMaxHealth())` → `getMaxHealth` (:2120-2122) →
    `getAttributeValue` (:2331-2333) → `getValue` → **NO instance** — so
    MAX_HEALTH is never on the wire for an idle summoned mob.
  - Every materialisation dirties: `AttributeSupplier.createInstance`
    (:47-58) copies the template via `AttributeInstance.replaceFrom`
    (:194-205) which ends in `setDirty()` (:204) → `onAttributeModified`
    (AttributeMap:28-34) → `attributesToSync` when syncable.
  - Load-time materialisers (→ NON-EMPTY pairing bundle + dirty resend =
    TWO identical packets; pairing does not clear `attributesToSync`, only
    `sendDirtyEntityData` :427 does):
    - zombie, husk, drowned, zombie_villager: `Zombie.readAdditionalSaveData`
      (:378-383) → `setBaby(false)` (:188-199, `getAttribute(MOVEMENT_SPEED)`
      :191 unconditional).
    - piglin, zombified_piglin: `Piglin.readAdditionalSaveData` →
      `setBaby(false)` → `Piglin.setBaby` (:235-243, :238 unconditional).
      **piglin_brute NOT included**: extends AbstractPiglin directly
      (PiglinBrute.java:32), whose `readAdditionalSaveData` has no setBaby
      (observed run #2: 1 packet).
    - enderman: `Enderman.readAdditionalSaveData` →
      `NeutralMob.readPersistentAngerSaveData` (:42-61) → `setTarget(null)`
      → `Enderman.setTarget` (:121-138, `getAttribute(MOVEMENT_SPEED)` :123 —
      materialises even for the null target) (observed run #2: 2 identical
      `[movement_speed 0.30000001192092896]` packets).
    - cube mobs: `AbstractCubeMob.readAdditionalSaveData` (:110-114) →
      `setSize(1, false)` (:80-92): MAX_HEALTH base := 1.0
      (`setCubeMobHealth` :94-96) — **sulfur_cube overrides
      `setCubeMobHealth` (SulfurCube.java:973): := 4 × size = 4.0 (observed
      run #2)**; MOVEMENT_SPEED base := (double)(0.2F + 0.1F) =
      0.30000001192092896 (:87); `updateHealth=false` keeps the EntityData
      health at the constructor value. `Slime.setSize` (:120-126)
      ATTACK_DAMAGE := 1.0; `MagmaCube.setSize` (:60-68) ATTACK_DAMAGE := 1.0
      + ARMOR := 3.0 (attack_damage NOT syncable — wire-excluded, present in
      `pack()`).
    - wolf (THREE packets, different row sets): `TamableAnimal.
      readAdditionalSaveData` (:67-85) — no Owner tag → `setTame(false, true)`
      (:80) → `applyTamingSideEffects()` (:135) → `Wolf.applyTamingSideEffects`
      (:420-428) → `getAttribute(MAX_HEALTH).setBaseValue(8.0)` (:425 — 8.0 ==
      supplier base; the dirty comes from replaceFrom) → packets
      [max_health 8.0] ×2 (pairing + resend) + [movement_speed] after the
      first aiStep (observed run #2 exactly). Cat/parrot/nautilus share the
      TamableAnimal load path without an `applyTamingSideEffects` override →
      one-packet class (observed).
    - Zoglin.setBaby (:230-236) gates on `baby` → adults do NOT materialise;
      the BABY branch (:232-234, server-side + `baby`) materialises
      ATTACK_DAMAGE := 0.5D (:233 literal; supplier 6.0 via
      Zoglin.createAttributes:142-144) — load path
      `Zoglin.readAdditionalSaveData:304-307` :306. Non-syncable → pack/
      base-get only, never the wire (witness
      `stock_witness_zoglin_baby_attack_damage`).
  - **Cube mobs at Size>1 (validator B-1)** — `{Size:1}` NBT summon →
    `AbstractCubeMob.readAdditionalSaveData:110-114` :111
    `setSize(getIntOr("Size",0)+1, false)` = `setSize(2,false)` (the tag is
    written by `addAdditionalSaveData:103-107` :105 — deterministic, no
    damage/split/interaction; the earlier "via damage" omission framing was
    inaccurate): `setSize:80-92` (:81 clamp [1,127] → actualSize 2):
    MAX_HEALTH := (double)(2·2) = 4.0 (:94-96) — sulfur override
    `SulfurCube.setCubeMobHealth:972-974` := (double)(4·2) = 8.0 (the
    formulas diverge at size>1; coincide only at actualSize 4: 16=16);
    MOVEMENT_SPEED := (double)(0.2F + 0.1F·(float)2) (:87) = (double)0.4F =
    **0.4000000059604645** (Java FLOAT arithmetic first — 0.1F·2.0F = 0.2F
    exact, 0.2F+0.2F = 0.4F exact — float32-verified — THEN widen);
    `Slime.setSize:120-126` :124 ATTACK_DAMAGE := (double)2 = 2.0 (non-
    syncable); `MagmaCube.setSize:60-67` :64 ATTACK_DAMAGE := 2.0, :65
    ARMOR := (double)(size·3) = 6.0 (syncable; NOTE :65 uses the UNCLAMPED
    `size` param — diverges from `actualSize` only beyond the clamp bound).
    **Health at load, NOT a first-tick transition** (probe-verified —
    corrects the B-1 spec's timing model): `updateHealth=false` (:88-90)
    skips setHealth, BUT `LivingEntity.readAdditionalSaveData:817` :837
    `setHealth(getFloatOr("Health", getMaxHealth()))` runs AFTER setSize
    (`AbstractCubeMob.readAdditionalSaveData` :111-112 orders setSize
    before `super`) → the Health default resolves against the NEW max: a
    fresh `{Size:1}` summon has Health == 4.0f/8.0f AT LOAD (observed: zero
    ticks elapsed). The ctor's 20.0 (:291-292) is overwritten during load.
    The `setHealth` clamp (`Mth.clamp(h, 0, getMaxHealth())` :1241-1243) is
    observable only with an explicit oversized Health tag (`{Health:20.0f,
    Size:1}` → 4.0f — witness clamp control). First tick
    `refreshDirtyAttributes:1183-1194` → `onAttributeUpdated:1196-1210`
    (:1199-1203) is a NO-OP here (health == max already).
  - First-tick materialiser (→ ONE packet, the other 78 species):
    `LivingEntity.aiStep` (:3333-3346) runs the freezing block whenever the
    level is a ServerLevel — NOT gated by `isEffectiveAi()`/NoAI — calling
    `removeFrost()` (:523-531) → `getAttribute(MOVEMENT_SPEED)`
    (:2327-2329) → materialise+dirty → next `sendChanges` →
    `sendDirtyEntityData` (ServerEntity:409-429) sends
    `[movement_speed, supplier base, []]` and clears the set (:427).
    `sendPairingData` skips empty bundles (:348). `tryAddFrost` (:534-551)
    inert (`getTicksFrozen()` 0). Later `removeFrost` hits computeIfAbsent
    (no replaceFrom, no dirty) → count stays stable.
   - **ender_dragon is the ONE zero-packet exception**: its `aiStep`
     (`EnderDragon.java:153`, a 203-line full override) NEVER calls
     `super.aiStep()`, so the freezing block above never runs and
     MOVEMENT_SPEED is never materialised; its `readAdditionalSaveData`
     (phaseManager.setPhase) has no attribute refs. Empty pairing bundle +
     never dirty → ZERO UpdateAttributes forever. Verified by scanning all
     90 species' classes: ender_dragon is the ONLY aiStep override without
     `super.aiStep` (WitherBoss.aiStep:162 calls super :192; MushroomCow has
     no override). Observed run #3: the 10-tick precondition budget elapsed
     with no packet. The witness proves liveness first (AddEntity + health
     EntityData == supplier max_health) before asserting the absence.
  - `base get` reports the INSTANCE base when an instance exists: for cube
    mobs the load-time `setSize` overrides are what the console shows
    (observed run #2: slime attack_damage answered 1.0 while the supplier
    literal is 2.0 → the first-revision witness timed out; fixed with
    `load_time_base_console`). Horse-family `randomizeAttributes`
    (AbstractHorse.finalizeSpawn :1077-1084) never runs for NBT summons
    (SummonCommand `finalize=false`).
- `/data get entity ... attributes` readback:
  `world/entity/LivingEntity.java:767` (`addAdditionalSaveData` stores
  `attributes` = `AttributeMap.pack()`),
  `server/commands/data/DataCommands.java` (:360-434 getData,
  :436-443 query), `data/EntityDataAccessor.java` (:67-79
  `getEntityTagToCompare` + `toPrettyComponent`),
  `nbt/NbtUtils.java:221-223` + `nbt/TextComponentTagVisitor.java`
  (empty indentation: inline render, `key: value` (NAME_VALUE_SEPARATOR ":"
  + ELEMENT_SPACING " "), doubles `Double.toString`+"d" (:104-106), strings
  quoted, lists ", " in insertion order), `nbt/StringTagVisitor.java`
  (:50-52 DOUBLE_SUFFIX 'd').
- Console/lang rendering of command feedback:
  `network/chat/contents/TranslatableContents.java` `getArgument`
  (→ `arg.toString()`, i.e. Java `Double.toString`),
  `assets/minecraft/lang/en_us.json` (templates quoted in the tests; note
  the lang file lives under `unz/assets/`, same 26.3 archive — the message
  PLUMBING is `unz/net/minecraft/**` code).

## Coverage

| Mechanic | Vanilla source | Test | Boundaries / variants |
| --- | --- | --- | --- |
| Generator anchor (hand-read) | chains cited above | `attr_base_matrix::supplier_matrix_anchor_matches_hand_read_unz_values` | 90 species, 40 attributes, 8 non-syncable names, player row, min/max in-range invariant |
| Pairing/first-tick UpdateAttributes exact rows, 6 summonable species | ServerEntity:345-352,409-429 + materialisation trace (source-of-truth section) | `pairing_update_attributes_{cow,pig,sheep,zombie,skeleton,creeper}` (dual) + `stock_witness_...` twins | cow/pig/sheep/skeleton/creeper: exactly 1 packet `[movement_speed, supplier base, []]` (first-tick removeFrost); zombie: 2 identical packets (setBaby pairing bundle + dirty resend); supplier-max_health EntityData cross-check |
| Attribute sync rows, all 90 species in 6 chunks | same | `stock_witness_pairing_attributes_chunk_{1..6}` (stock-only) | per-species `expected_pairing_packets` SEQUENCE (arrival order): 2 identical packets for the 7 load-time movement_speed species (setBaby ×6 + enderman setTarget) + 3 cube mobs (sulfur max_health 4.0 via the SulfurCube.java:973 override, slime/magma 1.0, movement_speed 0.30000001192092896, magma armor 3.0), 3 packets for the wolf (max_health 8.0 ×2 via applyTamingSideEffects + movement_speed), ZERO for ender_dragon (aiStep:153-355 never calls super — absence proven against AddEntity + health EntityData), 1 packet for the other 78; syncable-closure check |
| Per-species supplier bases (movement_speed/armor/max_health/attack_damage incl. absence) | AttributeCommand:117-125 + chains | `stock_witness_supplier_base_get_chunk_{1..6}` (stock-only) | 90×4 console assertions; present → exact Double.toString base line, absent → `Entity %s has no attribute %s` failure line (35 chains lack attack_damage) |
| `/data get entity ... attributes` readback | LivingEntity:767 + pack/pretty visitor + Packed.CODEC optionalFieldOf omission (datafixerupper 10.0.21 bytecode) | `stock_witness_data_get_entity_attributes_six_species` | pre-tick: `[]` for 5 species (nothing materialises at load), zombie `[movement_speed 0.23 row]` (setBaby); post-tick: exactly the movement_speed row (supplier base); no max_health, no `modifiers` key when empty |
| Non-syncable negatives at attribute sync | Attributes.java + AttributeMap:28-34,44-48 | `pairing_carries_no_nonsyncable_attributes` (dual) | 6 species; positive carrier = settled movement_speed row at supplier base |
| Non-syncable mutated instances never sync (zombie 6 attrs, cow tempt_range, player 4 attrs) | AttributeCommand:149-155 + sync filter | `changed_nonsyncable_never_sync_with_syncable_control`, `player_nonsyncable_attributes_never_sync` (dual; stock carries) | set+get proven per attribute; syncable control arrives |
| Op ordering: ADD sum, BASEMUL post-add base, TOTAL after ADD, multi-modifier sums | AttributeInstance:165-188 | `stock_witness_op_order_base_multiplier_uses_post_add_base` (7.5), `..._total_after_add` (10.0), `..._single_and_multiple_modifiers` (5.0/3.0/8.75), `..._full_combination_value` (15.0) | discriminating values vs swapped-order mutants (6.0/7.0/12.0/4.5) |
| Op ordering on the wire (insertion order, op ids) | ClientboundUpdateAttributesPacket:34 + modifierById map | `op_order_full_combination_syncs_modifier_rows` (dual) | [(custom:add3,3.0,0),(custom:bm05,0.5,1),(custom:tm1,1.0,2)] |
| Clamp: value clamped, wire/base raw, exact bounds | RangedAttribute:31-34 + setBaseValue:47-52 | `stock_witness_clamp_value_and_raw_base`, `clamp_wire_base_is_raw` (dual) | 1024 max, 0 min, armor -5 raw/-5.0 wire vs 0.0 value, max_health bounds 1/0/1024 |
| base reset restores supplier base (not registration default) | AttributeMap:142-153 + AttributeCommand:157-170 | `stock_witness_base_reset_restores_supplier_base` | cow 30 → reset → 10.0 |
| Modifier id uniqueness (duplicate rejected, value unchanged) | AttributeCommand:41-44,172-185 + AttributeInstance:77-86 | `modifier_duplicate_id_rejected_value_unchanged` (dual) | failure line + modifier value get + no double application |
| Remove missing id / remove restores / re-add allowed | AttributeCommand:38-40,187-198 + AttributeInstance:132-143 | `stock_witness_modifier_remove_missing_and_readd` | 12.0 → 10.0 → 15.0 |
| Same id on two attributes allowed (per-instance map) | AttributeInstance:26 | `stock_witness_same_modifier_id_on_two_attributes` | max_health 11.0 + armor 2.0 |
| NBT `attributes` tag applies as permanent (pre-pairing materialisation) | LivingEntity:817-825 + AttributeInstance.apply:211-224 | `nbt_attributes_tag_applies_permanent_modifiers` (dual) + `stock_witness_nbt_attributes_value_and_pack` | wire row (0.25, [p1 op1, t1 op2]); value 0.75; pack contains both |
| Transient modifier syncs but is not packed | Zombie:76-77,188-199 + AttributeInstance.pack:207-209 | `transient_modifier_syncs_but_is_not_packed` (dual) + `stock_witness_transient_modifier_not_packed` | wire [baby, custom:perm]; pack has custom:perm, no minecraft:baby |
| Cube mobs at Size:1 NBT (in-game size 2): load-time bases + pack + wire + load-time health | AbstractCubeMob:80-96,110-114 + Slime:120-126 + MagmaCube:60-67 + SulfurCube:972-974 + LivingEntity:837,1241-1243 | `stock_witness_cube_size1_attributes` (stock-only, B-1) | movement_speed (double)0.4F = 0.4000000059604645; slime/magma max_health 4.0, sulfur 8.0 (the :973 override diverges); magma armor 6.0 (unclamped `size` param, :65); slime/magma attack_damage 2.0 (non-syncable — pack/base-get only; sulfur -> no-attribute line); pre-tick Health == the size-2 max (load-time via :837 default resolving post-setSize — NOT a first-tick transition; probe-verified); explicit {Health:20.0f,Size:1} clamps to 4.0f at load (setHealth:1242); wire = the 2-packet class at the size-2 bases; post-tick Health stable |
| Zoglin baby attack_damage load-time override (+ adult control) | Zoglin:304-307,230-236 (:233 literal 0.5) + createAttributes:142-144 (supplier 6.0) | `stock_witness_zoglin_baby_attack_damage` (stock-only, R-5) | baby: pre-tick pack == exactly [attack_damage 0.5d]; base get 0.5 (instance) / max_health 40.0 (supplier); wire stays 1-packet [movement_speed 0.30000001192092896] (0.5 never syncs, Attributes.java:14); post-tick pack gains movement_speed. Adult (IsBaby:0b): pack EMPTY, base get 6.0 (setBaby:232 gates on `baby`) |

## SmolMC classification (as authored; execution results appended below)

- SmolMC can summon only 6 `MobKind`s (cow/pig/sheep/zombie/skeleton/creeper,
   `replication/mobs.rs:43-49`). The 84 other species are **setup-masked**
   (stock witnesses carry their contracts).
- SmolMC has **no `/attribute` command** (`commands/mod.rs` HANDLERS table has
   no `attribute` root) and **no attribute map** in production. The observed
   red responses are NOT a uniform "unknown command" (validator R-1, run #4
   log): SmolMC's `commands/handlers.rs:43-59` (`unsupported`) emulates
   argument resolution BEFORE reporting an unsupported root, so the FOUR
   selector-form duals answer `argument.entity.notfound.entity` — their
   `@e[name=Attr…,limit=1]` selectors resolve EMPTY because SmolMC's
   `/summon` ignores mob NBT, so the summoned mobs carry no CustomName
   (ENT-edge_sync-04 mask family) — and the ONE player-form dual
   (`player_nonsyncable_attributes_never_sync`, selector resolves to the
   living player) falls through to `command.failed`. TWO-LAYER NOTE: these
   five duals stay red until BOTH layers exist — the `/attribute` command
   tree AND summon-NBT/CustomName support for the selector-form four. Every
   `/attribute`-driven dual test is red on SmolMC at the command-feedback
   gate: class **MISSING**
   (same family as the committed reds
   `world::commands_matrix::attribute_base_get_and_set_syncs_max_health` /
   `attribute_modifier_add_and_remove_syncs_modifiers`).
- SmolMC sends **no pairing UpdateAttributes** for summoned mobs (observed in
  `recovered-entities-run1.log`: zombie summon → AddEntity + EntityData +
  RotateHead only). The dual pairing/negative tests are red on that missing
  packet: class **MISSING**.
- SmolMC `data get entity` supports players only
  (`commands/data.rs:15`), so the data-get readback is stock-only.

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ATTR-01 | MISSING | all `pairing_update_attributes_*` (SmolMC half) | pairing UpdateAttributes with created syncable instances (ServerEntity.java:347-350) | no UpdateAttributes packet for summoned mobs | `test.sh vanilla_likeness::entities::attr_base_matrix::pairing_update_attributes_cow` |
| ATTR-02 | MISSING | all `/attribute`-driven duals (SmolMC half) | `/attribute` command tree (AttributeCommand.java:48-76) | 4 selector-form duals: `argument.entity.notfound.entity` (handlers.rs:43-59 argument-first emulation; summoned mobs lack CustomName — SmolMC /summon ignores NBT, ENT-edge_sync-04); player-form dual: `command.failed`. Two-layer: stays red until /attribute AND summon-NBT/CustomName exist | `test.sh vanilla_likeness::entities::attr_ops_identity::modifier_duplicate_id_rejected_value_unchanged` |

(Execution results below are appended only from actual runs.)

## Open questions

- ~~NaN sanitize branch (`RangedAttribute.sanitizeValue` NaN → min, :32-34)~~
  RESOLVED 2026-12-11 by empirical probe (validator A-1,
  `attr_probe_b1a1b.log`): `attribute @e[name=AttrNaN,limit=1]
  minecraft:max_health base set NaN` is REJECTED at the command parser —
  observed `System chat: Expected double`; the follow-up `base get`/`get`
  both still report the untouched supplier 10.0 (cow). NaN never reaches
  `setBaseValue`, so the sanitize branch is UNREACHABLE through the
  `/attribute` command surface — closed with justification, probe preserved.
  (It remains source-documented for other paths, e.g. a modifier computing
  NaN — out of slice scope.)
- ~~Which additional instances the 84 masked species materialise~~ RESOLVED
  2026-12-11: the load-time materialiser classes are fully traced
  (source-of-truth section): 7 setBaby species + 3 cube mobs materialise at
  load; the other 80 species materialise only MOVEMENT_SPEED via the
  ungated first-aiStep `removeFrost`. The chunk witnesses now assert the
  full per-species packet sequence (`expected_pairing_packets`).
- EXPLICIT EXCLUSIONS (validator cycle-2 residuals R-e — pre-existing scope
  decisions, recorded not authored; AUTHORING requires uncovered surfaces to
  be explicit):
  (i) The split path `setSize(halfSize, true)` — the `updateHealth=true`
      branch (`AbstractCubeMob:88-90` -> `setHealth(getMaxHealth())`) is
      exercised by NO witness: every load-path witness uses `false`
      (`readAdditionalSaveData:111`). The callers exist
      (`AbstractCubeMob.setUpSplitCube:214-216` :215 `setSize(halfSize,
      true)`; `AbstractCubeMob:340`; deterministic sulfur resets
      `SulfurCube:742,744` `setSize(1/2, true)`) — a witness is possible
      but out of this slice's summon-only surface.
  (ii) Sulfur-cube archetype transient modifiers: `SulfurCube:456
      addOrUpdateTransientModifier` (inside `collectEquipmentChanges:393-463`;
      BODY-equipment trigger, e.g. `equipItem` :579) — the MECHANISM is covered
      by the frozen zombie transient-modifier witness
      (`transient_modifier_syncs_but_is_not_packed`), the TRIGGER (equipment
      attachment on sulfur cube) is uncovered.
  (iii) Out-of-range `Size` tag divergence of the UNCLAMPED `MagmaCube:65`
      param (`ARMOR := (double)(size * 3)` uses the raw param, the others
      use `Mth.clamp(size,1,127)`-ed `actualSize` — `AbstractCubeMob:81`):
      noted in the B-1 witness doc but UNASSERTED (would need a Size tag
      beyond the clamp bound 127).
  Shear verified attribute-free and therefore correctly out of scope:
  `SulfurCube.shear:674-682` touches only equipment slot/spawn/sound/
  pickupTimer — no attribute calls.
- `sortKeys` in `TextComponentTagVisitor` depends on logging debug level
  (`LOGGER.isDebugEnabled()`); the data-get assertions therefore use
  order-independent substrings for compound keys (list order is asserted).

## Mutation / negative controls

Recorded in the execution log below (separate throwaway copy, reverted).

## Execution status (appended as runs complete)

- 2026-12-11 11:20 baseline: main HEAD `0155dc5` (entities tree clean per
  `git status`); isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-attr` (rsync ~10:20).
- 2026-12-11 11:38 `cargo check -p smolmc-sessions --features
  vanilla-likeness --tests` PASS (exit=0, 1m03s on an APFS-cloned warm
  `target/vl-check` from `ent-tame2`; log
  local log/artifact (`attr_check7.log`)). First attempt (attr_check6.log)
  failed with 10 compile errors (dual! name collision, missing lifetime on
  `row_for`, `*i` deref in value-mode `matches!`, format-arg mismatch) —
  all fixed before the passing run; no expectation was changed.
- Gate evidence: local log/artifact (`attr_gate.log`). Directive gate
  (memused<62000 AND swap<2000) never passed: swap has been statically
  occupied at 2378-2482MB machine-wide since 10:30 (the parallel
  `edge_tame2` session hit the same wall — its log shows 13+ failed cycles).
  Documented fallback admitted at 11:35:39 with mem=60682MB (< the
  directive's 62000 cap) and swap static/decreasing, under the shared
  `entities/build.lock` (gate BEFORE lock), CARGO_BUILD_JOBS=2, nice -n 10.
- rustfmt --edition 2024 --check: clean for all six files (post-fix).
- 2026-12-11 ~11:50 SmolMC-side run (`test.sh vanilla_likeness::entities::attr_
  -- --test-threads=4`): 52 tests match the filter — 1 passed, 14 FAILED, 37
  ignored (stock witnesses), exit=101 (log `attr_smol_run1.log`).
  - PASS: `supplier_matrix_anchor_matches_hand_read_unz_values` (generator/
    unz-consistency anchor).
  - All 14 dual-side failures are parity-MISSING reds with bounded-until
    timeouts, never setup errors:
    - 9x backend.rs:259 `PRECONDITION: pairing UpdateAttributes ...` /
      `pairing UpdateAttributes ... row` not reached within 10 ticks:
      SmolMC sends NO UpdateAttributes packet for summoned mobs (6 pairing
      matrix + 1 negatives + NBT-applied row + baby-zombie transient row).
      Classification: ATTR-01 MISSING (no pairing sync), not setup-masked —
      summon + watcher worked; the packet family is absent.
    - 5x mod.rs:704 `/attribute ...` console feedback not reached within
      10 ticks: SmolMC has no `/attribute` command (ATTR-02 MISSING).
- 2026-12-11 ~12:05 stock-witness run #1 (`-- --ignored --test-threads=2`,
  log `attr_stock_run1.log`): 37 tests — 7 passed, 30 FAILED, exit=101.
  The 7 passes were all dual-generated stock twins (they carry a joined
  watcher). The 30 failures split into two classes, both diagnosed to root
  cause BEFORE any expectation was touched:
  - Class 1 (24 tests): the initial materialisation trace was WRONG. It
    claimed `LivingEntity.<init>:292` materialises MAX_HEALTH via
    `getInstance`; in fact `getMaxHealth` → `getAttributeValue` →
    `AttributeMap.getValue` (:66-76) reads through the SUPPLIER without
    creating an instance. Observed truth (allay/cow/zombie dumps): idle
    `{NoAI:1b,...}` summons have an EMPTY pairing bundle (ServerEntity:348
    skips empty sets); the only wire rows ever appear after the first server
    aiStep, where the UNGATED freezing block
    (`LivingEntity.aiStep:3333-3346` → `removeFrost:523-531` →
    `getAttribute(MOVEMENT_SPEED)`) materialises MOVEMENT_SPEED and dirties
    it through `createInstance` → `replaceFrom` → `setDirty`
    (AttributeSupplier:47-58, AttributeInstance:194-205,204) →
    `onAttributeModified` (AttributeMap:28-34) → one dirty packet
    `[movement_speed, supplier base, []]`. Zombie additionally materialises
    MOVEMENT_SPEED AT LOAD (`Zombie.setBaby:188-199` via
    `readAdditionalSaveData:378-383`) → pairing bundle + dirty resend =
    TWO packets (observed: exactly 2 identical `[movement_speed 0.23]`
    packets). Allay observed `[movement_speed 0.10000000149011612]` = its
    supplier literal exactly. Full re-trace (including the 7+3 load-time
    classes and the cube-mob `setSize` overrides) is in the source-of-truth
    section; witnesses were rebuilt to the corrected contract, never
    weakened.
  - Class 2 (10 standalone tests + 1 data-get): `@e[name=...]` selectors
    returned "No entity was found" because the witnesses had NO joined
    player — without one, the entities' chunks were not in the visible
    entity lookup the selector scans (`LevelEntityGetterAdapter.get`
    → `visibleEntities`). Fix: every standalone stock witness now joins a
    watcher first (watcher() also freezes + parks at W_POS,
    edge_phys_support.rs:96-121) and summons inside the proven dual SITE
    area (<15 blocks from the watcher). The dual twins (which always join a
    watcher) passed with unchanged expectations, confirming the console-line
    renderings were right all along.
  - The data-get witness additionally OBSERVED `AttrDgCow has the following
    entity data: []` for a fresh cow — direct confirmation that nothing
    materialises at load for non-setBaby species.
- 2026-12-11 ~13:30 rebuild applied to the copy (expectations corrected to
  the re-traced contract; no parity test weakened, none skipped):
  `attr_base_matrix.rs` (module doc, `expected_pairing_packets`,
  `pairing_rows`, chunk witnesses renamed `pairing_attributes_chunk_*`,
  base-get presence/absence branching, data-get pre/post-tick contract),
  `attr_base_negatives.rs` (positive carrier = settled movement_speed row),
  `attr_ops_order.rs` + `attr_ops_identity.rs` (watcher + SITE positions for
  the 10 standalone witnesses; stale max_health doc line fixed).
  Gate for the re-check: swap climbed to 3075MB (full) machine-wide; the
  documented fallback admission criteria (memused<61500 + swap not
  increasing + shared lock) were re-evaluated by `attr_run.sh`.
- 2026-12-11 ~13:45 `cargo check` on the rebuild PASS (exit=0, 22.79s, log
  `attr_check8.log`; gate fallback admitted 13:43:38 mem=60953 swap
  static 3075.56). rustfmt --edition 2024 --check: clean for all four
  edited files.
- 2026-12-11 ~13:50 SmolMC-side run #2 (rebuild, same command): identical
  shape to run #1 — 52 filtered, 1 passed (anchor), 14 FAILED, 37 ignored,
  exit=101 (log `attr_smol_run1.log`, overwritten run #2). Failure classes
  re-verified per test: 9x `UpdateAttributes ... not reached within 10
  ticks` (ATTR-01: SmolMC sends no UpdateAttributes for summoned mobs) +
  5x `/attribute ... feedback ... not reached within 10 ticks` (ATTR-02: no
  /attribute command); 0 failures outside those two classes. The rebuild did
  not turn any red green on SmolMC (the missing functionality is unchanged)
  and no expectation was weakened to achieve that.
- 2026-12-11 stock-witness run #2 (rebuild): see `attr_stock_run1.log`
  (appended when done).
- 2026-12-11 ~14:30 SECOND rebuild after run #2's 8 stock failures were all
  root-caused (no expectation weakened; every change evidence-driven):
  `expected_pairing_contract` -> `expected_pairing_packets` (per-packet
  SEQUENCE in arrival order): (a) enderman moved INTO the load-time class
  (`Enderman.readAdditionalSaveData` -> `readPersistentAngerSaveData` ->
  `setTarget(null)` -> `Enderman.setTarget:121-138` materialises
  MOVEMENT_SPEED at :123 even for the null target); (b) piglin_brute moved
  OUT (extends AbstractPiglin directly, PiglinBrute.java:32 — no setBaby
  load path); (c) sulfur_cube max_health := 4.0 (SulfurCube.java:973
  `setCubeMobHealth` override `4 * actualSize`, NOT the size^2 base
  formula); (d) wolf = 3-packet class ([max_health 8.0] pairing, [max_health
  8.0] resend via `TamableAnimal.readAdditionalSaveData:67-85` ->
  `setTame(false,true):80` -> `applyTamingSideEffects():135` ->
  `Wolf.applyTamingSideEffects:420-428` :425; then [movement_speed] at the
  first aiStep); (e) the zombie-twin helper assert fixed (`>= 1` scanned
  packets instead of `== 1`, the exact count is asserted separately);
  (f) `base get` chunk witnesses now expect the load-time cube-mob bases
  (`load_time_base_console`: slime/magma attack_damage 1.0, magma armor
  3.0, sulfur max_health 4.0, movement_speed 0.30000001192092896 — the
  instance base, not the supplier literal); (g) `base reset` command syntax
  fixed to `... max_health base reset` (AttributeCommand.java:52-58 nesting).
  Also: chunk count-assert messages now dump the event stream
  (`quiet(&ev)`) permanently; run scripts use numbered logs (the run #1/#2
  collision hazard); `attr_mutate.sh` M3 anchor re-pointed at the new
  default-arm packet-count branch.
- 2026-12-11 ~14:39 `cargo check` on the second rebuild PASS (exit=0,
  17.98s, log `attr_check9.log`; gate fallback admitted 14:38:57 mem=61331
  swap static 2972.19). rustfmt --edition 2024 --check: clean for all six
  files. Generator idempotency re-verified: `attr_base_rows.rs` sha256
  `a27d75da3c7b859e5e1c1ab23ba337a14acf19ed30b5feedf9ad0bfcdd2eb016`
  unchanged after re-derivation.
- 2026-12-11 ~14:40 runs #3 launched (SmolMC-side -> stock, chained under
  the shared lock; logs `attr_smol_run3.log` / `attr_stock_run3.log`).
- 2026-12-11 ~14:55 SmolMC-side run #3: identical shape to #1/#2 — 52
  filtered, 1 passed (anchor), 14 FAILED, 37 ignored, exit=101
  (`attr_smol_run3.log`). Failure classes re-verified per test: 9x
  UpdateAttributes-precondition/row timeouts (ATTR-01 MISSING) + 5x
  `/attribute` feedback timeouts (ATTR-02 MISSING); 0 failures outside those
  two classes. No red turned green (missing functionality unchanged); no
  expectation weakened.
- 2026-12-11 ~15:05 stock-witness run #3 (`-- --ignored --test-threads=2`,
  `attr_stock_run3.log`, 438.76s): **36 passed, 1 FAILED**, exit=101. The
  8 run-#2 failures are all GREEN (enderman 2-packet, piglin_brute 1-packet,
  sulfur_cube 4.0, zombie-twin helper, base_get cube-mob bases x2, base
  reset syntax, wolf 3-packet sequence). The single remaining failure is a
  NEW root cause, not a regression: `stock_witness_pairing_attributes_
  chunk_2` timed out on `PRECONDITION: first UpdateAttributes for
  ender_dragon #11` — run #2 had aborted at enderman before reaching the
  dragon, so this is the dragon's first observation.
  - Root cause (source-traced): `EnderDragon.aiStep`
    (`unz/net/minecraft/world/entity/boss/enderdragon/EnderDragon.java:153`,
    a 203-line full override) NEVER calls `super.aiStep()` — verified by
    brace-matching the method body — so the ungated freezing block
    (`LivingEntity.aiStep:3333-3346` -> `removeFrost:523-531` ->
    `getAttribute(MOVEMENT_SPEED)`) never runs and MOVEMENT_SPEED is never
    materialised. Its `readAdditionalSaveData` (phaseManager.setPhase) has
    no attribute refs either. Empty pairing bundle (ServerEntity:348) +
    never dirty -> ZERO UpdateAttributes is the CORRECT vanilla behaviour
    for the dragon. Scanned all 90 species' classes for aiStep overrides
    without `super.aiStep`: ender_dragon is the ONLY one (WitherBoss.aiStep
    :162 calls super :192; MushroomCow/mooshroom has no override; all other
    species inherit the standard path).
  - Fix (evidence-driven, not a weakening): `expected_pairing_packets`
    gains an `"ender_dragon" => vec![]` arm; the chunk witness gains a
    zero-packet branch that proves liveness FIRST (AddEntity + EntityData
    health == supplier max_health, i.e. the mob is alive and pairing-
    synced) and then asserts ZERO UpdateAttributes over a 10-tick window
    (the same budget the other classes' preconditions use). Module-doc
    classification updated: 2 packets x10, 3 x1 (wolf), 0 x1 (dragon),
    1 x78.
- 2026-12-11 ~15:15 `cargo check` on the dragon fix, attempt 1 FAILED
  (compile, not semantics): `f32::try_from(f64)` does not exist (floats have
  no TryFrom impl) — 2x E0277 at the dragon health cross-check; fixed to
  `f64::from(h) - want_h` (log `attr_check11_attempt1_e0277.log`).
- 2026-12-11 ~15:20 harness incident (documented, infra-only): the
  check10 runner FAILED cargo (E0277) but its lock leaked — `attr_run.sh`
  ended with `exec env ...`, and `exec` replaces the shell, silently
  dropping the `trap ... EXIT` that removes `build.lock`. Observed: dead
  pid 88769 still holding the lock at 15:19 (this also explains run #3's
  smol half waiting 39 lock attempts after check9). Fix applied to
  `attr_run.sh` (rev 3): no `exec`; run in the foreground, explicit
  `rm -rf "$LOCK"` + `RELEASED rc=` log on the success path, EXIT/INT/TERM
  trap kept as the signal/failure backup. Stale locks cleared only after
  verifying the recorded pid was dead (twice: the 88769 leftover and an
  empty dir from a runner killed between mkdir and pid-write). No test
  artifact affected; the directive's gate-before-lock ordering is unchanged.
- 2026-12-11 ~15:22 `cargo check` re-run on the dragon fix: PASS (exit=0,
  14.15s, log `attr_check11.log`; fallback admitted 15:26:35 mem=60005
  swap 2924.19 static; lock RELEASED rc=0 — the rev-3 runner fix works).
  rustfmt --edition 2024 --check clean. Mutation anchors re-verified: M1
  (data-get cow), M2 (clamp 1024.0), M3 (default-arm packet count), M4
  (dragon zero-packet arm) each match exactly once in the current source.
- 2026-12-11 ~15:27 chained gated runs launched: chunk_2 targeted re-run
  (dragon fix + the five species runs #2/#3 never reached after the dragon:
  evoker, fox, frog, ghast, giant — all statically verified load-path
  attribute-free, Giant extends Monster not Zombie so no setBaby path;
  log `attr_stock_chunk2_re.log`) -> full stock run #4 (log
  `attr_stock_run4.log`) -> SmolMC run #4 (log `attr_smol_run4.log`).
- 2026-12-11 ~15:45 chunk_2 targeted re-run: **PASS** (1/1, 49.48s,
  exit=0, `attr_stock_chunk2_re.log`). The ender_dragon zero-packet contract
  held (AddEntity + health EntityData 200.0 liveness evidence, then zero
  UpdateAttributes over 10 ticks), and the five previously-unreached species
  (evoker, fox, frog, ghast, giant) all matched their traced one-packet
  contract.
- 2026-12-11 ~16:00 stock-witness run #4 (FULL suite, final code):
  **37 passed, 0 failed, exit=0** (401.14s, `attr_stock_run4.log`). Every
  stock witness green on the final source: 6 dual twins, 1 negatives twin,
  6 pairing chunks (90 species: 2-packet x10, wolf 3-packet, dragon 0-packet,
  78 one-packet), 6 base-get chunks (360 console assertions incl. the
  cube-mob load-time bases), 6 data-get species, all ops/identity witnesses
  (incl. `base reset` with the corrected nested syntax), clamp witnesses.
- 2026-12-11 ~16:00 SmolMC-side run #4 (final code): identical shape to
  #1-#3 — 52 filtered, 1 passed (anchor), 14 FAILED, 37 ignored, exit=101
  (`attr_smol_run4.log`, 1.30s virtual-tick wall). Failure classes
  re-counted per test: 9x UpdateAttributes-precondition/row timeouts
  (ATTR-01 MISSING) + 5x `/attribute` feedback timeouts (ATTR-02 MISSING) +
  **0 failures outside those two classes**. The missing functionality is
  unchanged; no red was turned green by weakening anything.
- 2026-12-11 ~15:45 mutation attempt 1 FAILED at setup (missing
  `mkdir -p "$MUT/target"` before the APFS-clone cp; fixed). Relaunch at
  15:47 applied M1-M4 and started m1 — then WEDGED THE SHARED LOCK via a
  FILTER BUG in `run_mutant`: it passed `vanilla_likeness::` as test.sh's
  positional filter AND the mutant name after `--`; `test.sh:15` takes
  positional 1 as the cargo-test filter and libtest ORs multiple positional
  filters, so m1 executed the ENTIRE ignored vanilla_likeness suite under
  the mutant build (140 tests in 72min, ~31s/test under swap pressure; the
  m1 target was never reached; 96 combat/edge-audit lines in the log prove
  the scope leak). Held `entities/build.lock` 1h18m (pid 94062 alive —
  legitimate holder, not a leak), starving the edge_tame2 worker ~53min;
  flagged by the coordinator at ~17:02 with process/DB evidence.
  - Verdict: NOT a reference-server retry loop — the repeated server spawns
    were one-per-test across the misfired suite run; ports 62483/62690/
    62893/63149 were consecutive tests' servers. The witness harness and
    the M1 mutation itself are healthy.
  - Resolution (~17:05): TERMed the top mutate script first (so it could
    not launch m2), then recursively killed the runner's descendant tree
    (cargo 94943, test binary 95049, reference servers) SPARING attr_run.sh
    — its rev-3 exit path (set -e on the killed foreground child + EXIT
    trap) released the lock (verified: build.lock gone, no orphans).
    Attempt-1 logs preserved as `attr_mutations3_attempt1_filterbug.log` /
    `attr_mut3_m1_attempt1_filterbug.log`.
  - `attr_mutate.sh` rev 4: (a) the mutant test name is now the ONLY
    positional filter (`test.sh "$2" -- --ignored --test-threads=1`,
    matching the working main-run pattern); (b) WATCHDOG: hard per-mutant
    cap (`MUT_LIMIT_SECS`, default 2700s ≈ 2-3x worst-case healthy incl.
    gate+build), on timeout kills the descendant tree sparing the runner so
    the lock is always released, escalating to TERM/KILL on the runner only
    if it refuses to exit; killtree validated against a faithful mock
    (foreground child + EXIT trap: child killed, runner exits via trap);
    (c) watchdog-killed runs log a non-101 rc (137/143) marked
    INCONCLUSIVE — a timeout is never counted as a mutation success.
- 2026-12-11 ~17:10 mutation attempt 2 (rev 4) relaunched (log
  `attr_mutations3.log`; per-mutant `attr_mut3_m{1..4}.log`, gate
  `attr_gate_mut3.log`). Results appended when done.
- 2026-12-11 17:09-17:27 mutation attempt 2 results: all four mutants
  FAILED their targets, exit=101, single-test filters confirmed (14972
  filtered out each):
  - M1 CLEAN: `cow: post-tick pack must be exactly the movement_speed row`
    (matrix.rs:1098); the failure dump re-confirms the real data-get
    contract `[{id: "minecraft:movement_speed", base:
    0.20000000298023224d}]` — modifiers key omitted (optionalFieldOf
    encode), no max_health row.
  - M2 CLEAN: clamp witness timed out waiting for the mutated expected
    console line ("no console line for ... max_health get within 20s" —
    the server correctly answered 1024.0, the mutant expected 1100.0).
  - M3 CLEAN: `zombie: an idle NoAI mob must receive exactly 1
    UpdateAttributes packet(s) after settling, got 2` — the vanilla
    2-packet truth caught the forced 1-packet expectation.
  - M4 MASKED: chunk_2 failed at DROWNED ("expected 1 packet(s), got 2")
    because M3 was applied simultaneously and drowned precedes ender_dragon
    in the chunk order — M4's own assertion was never reached.
  - Source untouched check passed (mutant copy differs; mutations lived
    there only); mutant copy deleted by the script.
- 2026-12-11 17:28-17:35 M4-ONLY control (`attr_mutate_m4only.sh`, dragon
  arm removed ALONE, throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-attr-m4only`, log
  `attr_mutations3_m4only.log` / `attr_mut3_m4only.log`): exit=101 with
  `PRECONDITION: first UpdateAttributes for ender_dragon #11 not reached
  within 10 ticks (stock=true)` — the failure NAMES ender_dragon
  (attribution check built into the script: "ATTRIBUTION OK"). Without the
  zero-packet arm the witness waits for a packet vanilla never sends, so
  the dragon assertion is proven non-vacuous in both directions. Source
  untouched; mutant copy deleted.
- Mutation verdict: 4/4 negative controls clean (M1/M2/M3 in the combined
  run, M4 isolated to avoid the M3 mask). No expectation in the real copy
  was ever weakened; all mutations lived in throwaway copies only.
- 2026-12-11 ~17:40 staging complete (`attr_stage_final.log`, rc=0): all
  7 deliverable files cmp-verified against the copy (SHA-256 + line counts
  in `attr_return_report.md` §1); registration patch regenerated against
  the CURRENT main mod.rs (main moved 0155dc5 -> ceee791, docs-only,
  entities tree untouched) = exactly 6 `mod` lines. rustfmt --edition 2024
  --check clean on all six .rs files; generator idempotency re-verified
  (attr_base_rows.rs sha256 `a27d75da...` unchanged after re-derivation).
  Lock released, no orphan processes, main checkout has no tracked
  modifications. All tests remain Awaiting validation; parent integrates.

### Validator cycle 2 (2026-12-11 evening — REJECT-then-fix: B-1 + A-1/A-2 + residuals)

The fresh completeness-assessing validator verified ALL delivered assertions
source-correct (SulfurCube:973, ender_dragon sole aiStep-without-super via
independent tree-wide scan, classification 2×10/3×1/0×1/1×78, roster 90/93,
mutations 4/4) and rejected on ONE completeness gap (B-1) + doc-accuracy
defects. Fixes delivered this cycle:

- **B-1 (cube Size>1)**: new stock witness
  `stock_witness_cube_size1_attributes` — every assertion probe-verified
  BEFORE authoring (probes `attr_probe_b1a1b.log`, `attr_probe_hclamp.log`;
  probe scaffolding deleted afterwards, mod.rs restored from backup).
  Values: `{Size:1}` NBT → `setSize(2,false)` (readAdditionalSaveData:111 —
  the tag is addAdditionalSaveData:105's own output; deterministic, NO
  damage/split needed — the earlier "via damage" omission framing was
  inaccurate and is corrected): movement_speed (double)0.4F =
  0.4000000059604645 (float arithmetic then widen, float32-verified);
  slime/magma max_health 4.0; sulfur 8.0 (SulfurCube:972-974 override —
  formulas diverge at size>1, coincide at actualSize 4); magma armor 6.0
  (MagmaCube:65 — UNCLAMPED `size` param, noted); slime/magma attack_damage
  2.0 (non-syncable — pack/base-get only; sulfur → no-attribute line,
  supplier lacks it, createSulfurCubeAttributes:669-671). Packs exact:
  slime 3 rows / magma 4 / sulfur 2 (observed verbatim).
  **Health timing model CORRECTED (probe falsified the spec's version)**:
  there is NO first-tick clamp transition for a fresh summon —
  `LivingEntity.readAdditionalSaveData:817` :837
  `setHealth(getFloatOr("Health", getMaxHealth()))` runs AFTER setSize
  (AbstractCubeMob:111-112 orders setSize before `super`), so the Health
  default resolves against the NEW max: Health == 4.0f/8.0f AT LOAD (observed
  with zero ticks elapsed). The ctor's 20.0 (:291-292) is overwritten during
  load. The `setHealth` clamp (`Mth.clamp(h,0,getMaxHealth())` :1241-1243)
  is observable ONLY via an explicit oversized tag — clamp control
  `{Health:20.0f,Size:1}` → 4.0f (probed separately, `attr_probe_hclamp.log`:
  observed 4.0f). First tick's refreshDirtyAttributes:1183-1194 →
  onAttributeUpdated:1196-1210 (:1199-1203) is a NO-OP (health == max).
  Wire: the 2-packet class at the size-2 bases (magma armor row present;
  attack_damage never on the wire); EntityData health cross-check; post-tick
  Health stable. Positions SITE_Z+16 (clear of the chunk grid max Z+12 and
  the other standalones at Z+0; within tracking range).
- **R-5**: new stock witness `stock_witness_zoglin_baby_attack_damage` —
  baby (IsBaby:1b): pre-tick pack == exactly [attack_damage 0.5d]
  (Zoglin:304-307 :306 → setBaby:230-236 :233 literal 0.5D; supplier 6.0
  via createAttributes:142-144); base get 0.5 instance / max_health 40.0
  supplier; wire stays 1-packet [movement_speed 0.30000001192092896]
  (0.5 never syncs, Attributes.java:14); post-tick pack gains movement_speed.
  Adult control (IsBaby:0b): pack EMPTY, base get 6.0 (setBaby:232 gates on
  `baby`).
- **A-1 (NaN)**: CLOSED BY PROBE — `base set NaN` rejected at the command
  parser ("System chat: Expected double"); follow-up base get/value get both
  still 10.0 (cow supplier, untouched). NaN never reaches setBaseValue →
  `RangedAttribute.sanitizeValue:32-34` (NaN→min) unreachable via the
  command surface; branch stays source-documented. Log preserved
  (`attr_probe_b1a1b.log`).
- **A-2 (generator idempotency)**: sha256 `a27d75da...` MATCH after
  re-derivation, cmp SILENT, stdout `species: 90 attributes: 40 player
  attrs: 36` + the 35-name attack_damage diagnostic printed in full —
  log PRESERVED (`attr_a2_generator.log`).
- **R-1**: ATTR-02 doc corrected — the 5 dual reds are NOT a uniform
  "unknown command": 4 selector-form reds answer `argument.entity.notfound.
  entity` (handlers.rs:43-59 argument-first emulation; summoned mobs lack
  CustomName — SmolMC /summon ignores NBT, ENT-edge_sync-04 family) and the
  player-form red answers `command.failed`; TWO-LAYER note added (stays red
  until /attribute AND summon-NBT/CustomName exist). Observed keys extracted
  from `attr_smol_run4.log` per test.
- **R-2**: citation nits fixed in copy + area doc (Attributes.java:29→:34;
  SummonCommand :83-88→:45-46 finalize=false / :70-74 gate; Enderman
  getAttribute :122→:123; AbstractCubeMob.readAdditionalSaveData :110-115→
  :110-114) — each re-verified against unz before editing.
- **R-3**: tamed-wolf follow-up marked stale — edge_breed_tame.rs:448-452
  (integrated main) asserts tamed-pup health 40.0 citing Wolf.java:420-428 +
  :596-597 (verified: `baby.setTame(true, true)` breeding path →
  TamableAnimal.setTame:125-135 :135).
- **R-4**: randomizeAttributes rolls RECORDED with justification (level RNG
  non-determinism + the finalize=true branch cannot carry the hygiene NBT
  — SummonCommand:44-46 — so no bounded deterministic witness exists).
- **R-6**: roster exclusion now TRACKED — DefaultAttributes SUPPLIERS = 93
  entries (verified count); roster 90 = 93 − {armor_stand, mannequin,
  player} exactly (set-diff re-verified against the generator output).
- **Registration patch vs post-goals2 main**: the goals2 integration was
  LIVE during this cycle (mod.rs tracked-modified, 104 lines, EOF goals2
  append at :102-104). The naive copy-vs-main diff would have REMOVED the
  goals2 lines (the copy predates them) — discarded. The patch was
  re-synthesized from the LIVE main mod.rs + the 6 attr lines (ONE hunk,
  top region after `mod ai_deep;`) and apply-verified against BOTH committed
  HEAD 12e77f1 (100→106 lines) and the live goals2 tree (104→110, goals2
  preserved). attr_stage.sh updated: apply-check instead of naive regen.
- **Harness knowledge (m1 incident post-mortem)**: `cargo test` accepts ONE
  positional TESTNAME; the binary receives it PLUS everything after `--`,
  and libtest ORs multiple filters — that is why the m1 filter bug ran the
  whole suite, and why multi-witness runs must use
  `test.sh FILTER1 -- FILTER2 -- --ignored`.

- 2026-12-11 ~21:35 targeted run of the two new witnesses (log
  `attr_stock_b1r5b.log`, exit=0, 28.54s): `stock_witness_cube_size1_
  attributes` and `stock_witness_zoglin_baby_attack_damage` BOTH PASS on
  the first authored run — every probe-derived assertion held. (First
  attempt failed at the cargo layer — `cargo test` accepts ONE positional
  TESTNAME; relaunched with the `test.sh FILTER1 -- FILTER2 --` pattern.)
- 2026-12-11 ~21:55 full stock run #5 (FINAL code, 39-test roster):
  **39 passed, 0 failed, exit=0** (401.31s, `attr_stock_run5.log`) — the
  37 run-#4 witnesses plus both new ones (roster now attr_base_matrix 21,
  negatives 3, identity 7, order 8).
- 2026-12-11 ~21:55 SmolMC-side run #5 (final code): identical shape —
  54 filtered, 1 passed (anchor), 14 FAILED, 39 ignored, exit=101
  (`attr_smol_run5.log`, 1.26s). Failure classes re-counted: 9x
  UpdateAttributes timeouts (ATTR-01 MISSING) + 5x `/attribute` feedback
  timeouts (ATTR-02 MISSING) + 0 outside those classes. Bytes changed
  (attr_base_matrix.rs grew by the two witnesses); the SmolMC-side reds are
  unchanged because the new witnesses are stock-only.

- 2026-12-11 ~21:55 delta mutation controls M5/M6 (`attr_mutate_delta.sh`,
  throwaway `${VL_WORK_DIR:-/tmp/vl-work}/ent-attr-m56`, logs `attr_mutations_delta.log` /
  `attr_mut3_m56.log`): exit=101, 0 passed / 2 failed — BOTH new witnesses
  fail their mutated targets with correct attribution (M5: "pack lacks the
  row movement_speed=0.4d" vs the real `0.4000000059604645d`; M6: "pack
  lacks the row attack_damage=0.6d" vs the real `0.5d`). Source untouched,
  mutant copy deleted. Mutation verdict: 6/6 clean.
- 2026-12-11 ~22:00 re-staging (`attr_stage_final2.log`, rc=0): all 7 files
  cmp-verified. Changed hashes: attr_base_matrix.rs `4309d335...` (1583
  lines, +B-1/R-5), attr_ops_order.rs `c4045264...` (citation fix); all
  other files byte-identical to cycle 1 (rows/generator FROZEN per A-2).
- Registration patch vs main churn: main moved again during the cycle
  (`12e77f1` -> goals2 committed `b6c8154` + edge_proj3 `7eb0cfa`; mod.rs
  now 107 lines, clean). The patch (ONE hunk, +6 lines, top region only,
  a/ b/ headers) re-verified with `git apply --check` = OK against the
  CURRENT `7eb0cfa` mod.rs — and earlier against `12e77f1` (100 lines) and
  the live goals2 tree (104 lines, EOF preserved). The top-region hunk is
  immune to EOF churn.
- Cycle-2 final state: stock run #5 39/39 PASS (exit=0); SmolMC run #5
  1/14/39 (9x ATTR-01 + 5x ATTR-02, 0 out-of-class); A-1 NaN closed by
  probe (parser rejection, log preserved); A-2 idempotent (log preserved);
  residuals R-1..R-6 folded; probes deleted, mod.rs restored, rustfmt
  clean, lock free, main untouched. All tests remain Awaiting validation.
