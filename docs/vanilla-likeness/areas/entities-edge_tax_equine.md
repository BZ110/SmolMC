# Entities edge slice `edge_tax_equine` — TYPE-AXIS EQUINE family: horse temper NBT / ridden jump / eating flag / jump-strength attribute; chested jump-sound matrix + chest equip + chest death-drop; llama eating-flag negative / caravan chain / single-spit unwind / owner-gated spit damage

Slice: **edge_tax_equine** (entities E-family; entity-type-taxonomy
scout gap row "horse taming/jump/variants/chest/temper; llama
strength/caravan/spit" — `COVERAGE_ENTITIES.md` §ENTITY-TYPE TAXONOMY
scout). Mode: EXPAND/TESTS-ONLY (no production, no shared-harness, no
existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-equine` (created from
the main checkout via `scripts/vanilla_likeness/isolated_copy.sh
ent-tax-equine` at base `72d9a8e`; main moved to `58a946a` (edge_mobcombat
integrated) DURING the slice — the slice files are disjoint from
mobcombat, the registration patch is generated against the LIVE main
bytes, and the copy was NOT refreshed over unrecovered work). Staging:
local staging directory (manifest
`edge_tax_equine_staging.sha`, patch
`edge_tax_equine_registration.patch`). All tests are
**gate-1 validated — INTEGRATED in `a9f70b4` (automated review, 2026-12-13; fresh non-author sessions; NOT independent human review).**

Files (all new; registered by APPENDING to the copy's
`entities/mod.rs` — rustfmt-alphabetical block):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_equine_support.rs`
  (helpers + the wire-shape/mechanism inventory; 1 pure unit test —
  `edge_tax_equine_uuid_nbt_roundtrip`, the Owner-NBT int-array layout
  self-check against `UUIDUtil.uuidFromIntArray` semantics)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_equine_horse.rs`
  (6 dual scenarios — H1 temper-negative, H2 temper-over-max, H3 saddled
  jump gate + no-impulse, H4 unsaddled control, H5 eating-flag lifecycle,
  H6 jump-strength attribute sync)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_equine_chested.rs`
  (3 dual scenarios — C1 chested jump-sound matrix + llama saddle-tag
  gate, C2 chest-equip tamed gate + species sounds, C3 chest-block death
  drop)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_equine_llama.rs`
  (5 dual scenarios — L1 eating-flag negative, L2 caravan chain, L3
  single-spit unwind, L4 owner-gated spit damage positive, L5 ownerless
  negative)

`mod.rs` lines appended (exact, rustfmt order):

```rust
mod edge_tax_equine_chested;
mod edge_tax_equine_horse;
mod edge_tax_equine_llama;
mod edge_tax_equine_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 14 scenarios
→ 14 SmolMC tests + 14 stock witnesses + 1 support unit test = 29
registered tests.

## Scope and dedup (verified by reading the covering files)

This slice owns the TYPE-AXIS EQUINE residuals the scout row named, MINUS
what the integrated slices already pin. Per-family disposition:

- **Horse taming** — CLOSED by `edge_tame2` (mount-driven tame, temper
  economy via FEEDS, temper-0 first-roll failure + the +5/session ramp,
  saturation at 100, makeMad standing guard, food-tag matrix, heal
  matrix). CITED, not re-pinned. This slice adds only the **NBT-loaded
  temper values** the feed ramp never reached (`{Temper:-5}`,
  `{Temper:150}` — the read path `getIntOr("Temper", 0)`
  AbstractHorse.java:845, which clamps NOTHING on load).
- **Horse/llama breeding** — CLOSED by `edge_breed2` (full lifecycle,
  canParent clauses, mule/donkey crosses, sterility, undead
  impossibility). CITED. Donkey/mule residual ownership: THIS slice owns
  their chest-equip + jump-sound rows (C1/C2); breeding stays cited.
- **Vehicle physics / mounted control** — `edge_ride`/`edge_ride2` own
  boats/carts/rails (V06-V27) incl. `SetPassengers` mount/eject sequences
  and `MoveVehicle` corrections. The MOUNT legs this slice uses (empty-
  hand interact → `doPlayerRide` → SetPassengers) are the tame2-proven
  pattern, re-used not re-pinned; the RIDDEN-JUMP packet path
  (START_RIDING_JUMP) is NOT covered by ride2 (its "zero-then-jump"
  motion is cart physics) — new here (H3/H4/C1).
- **Loot** — `edge_loot2` is the loot-TABLE data catalog (entities/donkey
  leather 0-2 row etc.) and `loot_xp_matrix` the 9-species XP wire ranges
  (horse/llama NOT among the 9 — grep-verified). The chest-BLOCK death
  drop (C3) is a CODE path (`AbstractChestedHorse.dropEquipment` 79-86,
  called from `dropAllDeathLoot` LivingEntity.java:1657 OUTSIDE the
  `shouldDropLoot` gate) — not a loot-table row — new here.
- **Sounds** — `edge_sounds` (G16) covered cow/pig ambient/cadence/step;
  the horse/donkey/mule/llama AMBIENT variant registries are a named gap
  of that slice (see "Not yet covered") — not owned here. The JUMP/CHEST/
  SPIT/LEASH sounds this slice asserts are action sounds with exact
  call-site literals — distinct from the ambient-variant family.
- **Projectiles** — `edge_proj3` J25 owns the llama-spit FLIGHT LAW
  (drag 0.99 / gravity 0.06 recurrence) + the provocation→first-spit
  cadence, and explicitly left the entity-hit branch unasserted (RNG
  aim). L3 owns the single-spit UNWIND (didSpit), L4/L5 own the
  owner-gated hit damage — all new. Combat owns the `minecraft:spit`
  DAMAGE TYPE semantics via `/damage` (`edge_audit_exhaustion` spit row,
  `generated_damage_types`) — CITED.
- **Variant sync** — `edge_spawn_nbt::int_variant_tags` pins the horse
  index-19 raw pass-through (Variant:1030/99999 unvalidated) + the llama
  index-21 CLAMP; `edge_breed2` pins the offspring variant packing. CITED,
  not re-pinned (see "Not yet covered" for the WRAP-semantics residual).
- **Attributes** — `attr_base` is the 90-SPECIES base-attribute matrix
  (`attr_base_support.rs:143-145` asserts `SPECIES_ATTRS.len() == 90`;
  the 6 SmolMC-summonable species run dual, the other 84 stock-only —
  `attr_base_matrix.rs:112-116`). Its GENERATED matrix DOES carry equine
  JUMP_STRENGTH rows (horse 0.7 `attr_base_rows.rs:6651-6654`; donkey
  0.5 `:3801`; llama 0.5 `:7365`; mule 0.5 `:7896`; skeleton_horse
  0.7 `:11460`; trader_llama 0.5 `:13218`; zombie_horse 0.7 `:15696`),
  and its console witness uses the same `/attribute ... base get`
  surface (`attr_base_matrix.rs:926-973`) — BUT no EXECUTED witness reads
  equine jump_strength: the base-get loop covers `ATTR_DISPLAY` = exactly
  4 attributes (attack_damage/armor/max_health/movement_speed —
  `attr_base_support.rs:157-162`) and the hand-read anchor spot-checks
  only horse max_health/movement_speed (`attr_base_matrix.rs:260-262`).
  H6 is the FIRST executed pin of the equine jump-strength bases + the
  natural randomization range — no executed duplicate exists. The
  natural-row MAX_HEALTH companion ([15,30] wire range) is already
  pinned by `attributes_matrix.rs:43-50` (cited; NOT edge_tame2 —
  tame2 itself defers to attributes_matrix, `edge_tame2_horse.rs:17`).
- **Tame flag / standing flag readers, pen/frac-summon geometry, roll
  windows, mount-sweep one-window discipline** — `edge_tame2` support
  helpers re-used via the established chain (`edge_tax_equine_support`
  re-exports `edge_tame2_support::*`).

## Scout-row refutations (source-derived — the brief's "grounded scoping")

1. **"horse TEMPER (the 0-10 temper system: feed/sight/charge cycle,
   `AbstractHorse.getTemper`/`increaseTemper`/`decreaseTemper` — derive
   the exact probabilities + the charge-attack window)"** — REFUTED for
   this build: `getMaxTemper()` = **100** (AbstractHorse.java:414-416);
   there is NO `increaseTemper`/`decreaseTemper` pair (the API is
   `getTemper`/`setTemper`/`modifyTemper`, 271-284); there is NO
   charge/buck attack anywhere in the equine package (grep-verified: the
   temper consumers are `RunAroundLikeCrazyGoal`, the `handleEating` gate
   506 and NBT 835/845 ONLY). The REAL contract is the mount-roll step
   function (H1/H2 pin the two deterministic extremes). The F18-redesign
   discipline applies: the row was redesigned to pin the real vanilla
   contract.
2. **"llama STRENGTH (caravan size scaling)"** — REFUTED: strength does
   NOT scale with caravan size (the caravan goal never reads strength —
   LlamaFollowCaravanGoal.java全文). Strength's real consumers: the
   CHEST inventory columns (`getInventoryColumns` = hasChest ? strength :
   0 — Llama.java:296-298; `getInventorySize(columns) = columns·3` —
   AbstractMountInventoryMenu.java:91-93 → llama chest = strength·3
   slots, 3-15) + breeding inheritance (`edge_tame2` cited). The
   menu-open observable is unreachable in the harness (secondary-use
   inventory — tame2 trap 10) — recorded, not asserted.
3. **"llama spit — projectile type" inheritance fact**: the Llama has NO
   `playJumpSound` override, so it would inherit `entity.horse.jump` —
   but the path is UNREACHABLE for llamas: the `minecraft:can_equip_saddle`
   tag (data: horse, skeleton_horse, zombie_horse, donkey, mule, pig,
   strider, camel, camel_husk, nautilus, zombie_nautilus — NO llama) +
   `Equippable.canBeEquippedBy` (Equippable.java:113-115) make
   `isSaddled()` permanently false for a llama → `canJump()` false → the
   jump packet is a no-op. C1 pins the gate; the dead inheritance is
   recorded, not asserted.
 4. **"equine attribute — tracking-start sync of JUMP_STRENGTH" (this
    slice's own round-1 premise)** — REFUTED by round-1 stock evidence +
    source: an idle NBT summon has NO attribute instances at pairing time
    (lazy `computeIfAbsent` creation — AttributeMap.java:50-54), the
    pairing bundle is empty (ServerEntity.java:345-352 — non-empty only),
    and round 1 observed exactly ONE UpdateAttributes for the `{}`-horse
    (the removeFrost MOVEMENT_SPEED dirty sync — the `attr_base`
    1-packet class). H6 was REDESIGNED to the two source-true surfaces:
    console `/attribute ... base get` (supplier fallback) for the NBT
    rows, wire bundle for the natural (finalize-materialized) row.

## SmolMC surface investigation (evidence-based, per the brief)

- **Spawnable roster**: `MobKind` = exactly 6 kinds
  (cow/pig/sheep/zombie/skeleton/creeper — `crates/sessions/src/
  replication/mobs.rs:43-63`); `MobKind::from_name` returns None for
  horse/llama/donkey/mule/llama_spit/trader_llama.
- **`/summon` rejection**: the special roster (`commands/handlers.rs`
  `summoned`) covers tnt/lightning_bolt/snowball/egg/ender_pearl/arrow
  ONLY; everything else falls to `MobKind::from_name` → None →
  `CommandError::new("commands.summon.failed")` (handlers.rs:912-914).
  Verified behavior: every equine/spit summon replies
  `commands.summon.failed` → the shared `cmd` helper panics with the
  vanilla key (the documented MISSING FUNCTIONALITY setup-mask class,
  ENT-edge_tame2-01 family). L4/L5 mask at the LLAMA_SPIT summon (the
  cow leg succeeds first — `commands.summon.success[entity.minecraft.cow]`
  in the round-1 log).
- **SNBT int-array fixture defect — caught, root-caused, fixed (revision 1)**:
  the round-1 L4 fixture carried the Owner tag as `{Motion:[...],Owner:[I;a;b;c;d]}`
  (ALL-semicolon elements) and SmolMC replied `parsing.expected[]]` at the
  first `;`. Root cause in `unz/`: the all-semicolon form is invalid SNBT
  on VANILLA too — `SnbtGrammar.java:638` separates typed-array entries
  with `,` (`repeatedWithTrailingSeparator(integerLiteralRule, …, ',')`;
  the `;` belongs ONLY to the `[I;` prefix marker), and vanilla's own
  printer emits `[I;a,b,c,d]` (`StringTagVisitor.visitIntArray:71-85`).
  SmolMC's parser matches the vanilla grammar exactly on this point
  (`snbt.rs:240-262`: `[B;`/`[I;`/`[L;` prefix + comma-separated entries)
  — NO grammar divergence finding (the round-1 claim of one is hereby
  RETRACTED); `edge_patrol` trap 12 had already documented the same
  convention empirically. The fixture was corrected to
  `[I;2113929216,0,0,1]` (helper `uuid_nbt_ints` + the roundtrip unit
  test); after the fix L4 masks as the uniform `commands.summon.failed`
  (unknown entity kind), like every other equine/spit leg.
- **No equine concepts in production**: grep-verified 2026-12-13 —
  zero `temper`/`caravan`/`jump_strength` matches outside
  `vanilla_likeness/` in `crates/sessions/src/`; the projectile roster
  (`replication/entities.rs`) has ENTITY_ARROW but no spit. No equine-
  adjacent entity is summonable on SmolMC.
- Classification: every SmolMC leg is a SETUP MASK (uniform
  `commands.summon.failed`); the stock witnesses carry the contract.
  **SUPERSEDED by the U7 wave (2026-12-20) — see "U7 UNMASK STATUS": horse/
  llama/llama_spit now summon; the 11 in-scope rows re-classify to 8 setup-mask
  + 2 genuine defect reds + 1 green.**

## The mechanism (source inventory — all verified in `unz/`)

- **Temper**: plain field (AbstractHorse.java:140 — NO wire surface,
  tame2 trap 2); `modifyTemper` clamps [0, max] (279-284); NBT read
  `getIntOr("Temper", 0)` NO clamp (845), write 835; `getMaxTemper` 100
  (414-416). Roll: `RunAroundLikeCrazyGoal.tick` 53-79 — gate
  `!isTamed && nextInt(adjustedTickDelay(50)) == 0` (54); Player
  passenger → `maxTemper > 0 && nextInt(maxTemper) < temper` →
  `tameWithName` + RETURN (66-68); else `modifyTemper(5)` (71) →
  `ejectPassengers` + `makeMad` + broadcast 6 (74-76). Cadence:
  `adjustedTickDelay(50)` = 25 (Goal.java:48-50); selection every 2
  id-ticks → 1/50 per tick → P(no roll in 1800) = (24/25)^900 < 1.2e-10
  (the tame2 arithmetic). Step function: temper ≥ 100 → always tame;
  temper ≤ 0 → never; (0,100) → probabilistic (tame2's ramp band).
  Failure-ramp arithmetic (H1's discriminator): `{Temper:-5}` fail →
  clamp(-5+5) = 0 → session 2 STILL deterministic; a default-0 horse
  ramps to 5 after session 1 (session 2 probabilistic — P(untamed after
  900 rolls) = 0.95^900 ≈ 1e-20).
- **Jump**: Action ordinals (ServerboundPlayerCommandPacket.java:61):
  START_RIDING_JUMP 3 / STOP_RIDING_JUMP 4; handler
  (ServerGamePacketListenerImpl.java:2000-2008):
  `getControlledVehicle()` (Entity.java:4029-4031) `instanceof
  PlayerRideableJumping` + `canJump() && data > 0` → `handleStartJump`.
  `getControllingPassenger` (AbstractHorse.java:1005-1017) requires
  `isSaddled()`; Entity default null (Entity.java:3878-3880).
  `isSaddled` = hasItemInSlot && isEquippableInSlot (Mob.java:925-935);
  `isEquippableInSlot` (LivingEntity.java:4245-4249) = Equippable slot
  match + `canUseSlot` (SADDLE BASE gate :255-257: isAlive && !isBaby
  && isTamed — binds donkey/mule, no override; horse :237-240 /
  skeleton_horse :181-183 override → unconditional true, so the
  item-slot + tag gates carry there) +
  `canBeEquippedBy` (Equippable.java:113-115 — the can_equip_saddle tag;
  llama excluded). `handleStartJump` (937-941): allowStandSliding +
  `standIfPossible` (731-736 — server passes `!isClientSide()`
  unconditionally; `canPerformRearing` true base 359-361, FALSE llama
  Llama.java:256-258) → `setStanding(20)` (716-720; clear at
  615-617 after 20 decrements) + `playJumpSound` (826-828:
  entity.horse.jump 0.4/1.0; Donkey DONKEY_JUMP 52-55; Mule MULE_JUMP
  45-48). **NO impulse**: `executeRidersJump` (811-824) needs
  `playerJumpPendingScale > 0` (tickRidden 769-775) — written ONLY by
  `onPlayerJump` (918-929) which has NO CALLER in this build
  (grep-verified; `getPlayerJumpPendingScale`
  PlayerRideableJumping.java:17-19 dead with it). `handlePlayerInput`
  (ServerGamePacketListenerImpl.java:435-443) does NOT jump (input +
  shift only).
- **Jump-strength attribute**: `getJumpPower(multiplier)`
  (LivingEntity.java:2509-2511) = JUMP_STRENGTH·multiplier·
  blockJumpFactor + jumpBoost; JUMP_STRENGTH syncable
  (Attributes.java:30). **LAZY INSTANCES** (round-1 correction — the
  original "tracking-start sends ALL syncable attributes" premise is
  FALSE for idle NBT summons): `AttributeMap.getInstance`
  (AttributeMap.java:50-54) creates instances via `computeIfAbsent`;
  `getValue`/`getBaseValue` (66-76) fall back to the SUPPLIER when no
  instance exists; the tracking-start pairing bundle
  (ServerEntity.java:345-352) carries only INSTANTIATED syncable
  attributes and only when NON-EMPTY (the `attr_base` trace — an idle
  horse summon syncs exactly ONE UpdateAttributes: the removeFrost
  MOVEMENT_SPEED dirty sync, the 1-packet class; round-1 observed
  `[26]`). `Horse.randomizeAttributes` (53-64) MATERIALIZES MAX_HEALTH /
  MOVEMENT_SPEED / JUMP_STRENGTH via `getAttribute` = `getInstance`
  (LivingEntity.java:2327-2329) — but only when finalizeSpawn runs, and
  SummonCommand.java:41-46 gates finalize on the ABSENCE of the NBT
  argument (any NBT, even `{}` → finalize=false — tame2 trap 5).
  Bases: horse 0.7 (createBaseHorseAttributes 405-407); chested 0.5 +
  speed 0.175 (AbstractChestedHorse.java:61-63). Natural:
  `generateJumpStrength` = 0.4 + 0.2·(d1+d2+d3) ∈ [0.4, 1.0) (984-986).
  Console observation: `/attribute <sel> minecraft:jump_strength base
  get` → AttributeCommand.getAttributeBase (117-125) → getEntityWithAttribute
  (97-104 — hasAttribute = supplier check) → AttributeMap.getBaseValue
  (72-76 — supplier fallback); template
  `commands.attribute.base_value.get.success` = "The base value of
  attribute %s for entity %s is %s" (lang en_us.json).
- **Eating flag**: FLAG_EATING 0x10 (AbstractHorse.java:125); NBT
  `EatingHaystack` (833/843); `aiStep` 574-583 — the WHOLE block (SET
  575-577 RNG `nextInt(300)` + grass-below; CLEAR 579-582
  `++eatingCounter > 50`) is gated by `canEatGrass()` (574 — base true
  603-605; **Llama FALSE** Llama.java:433-435). `eatingCounter` (134)
  starts 0 → NBT-loaded eating clears on the 51st aiStep (horse) / NEVER
  (llama). `aiStep` is NOT NoAI-gated (only serverAiStep/goals — the
  tame2 burnUndead precedent). `doPlayerRide` 520 clears eating (fixtures
  stay unmounted).
- **Chest**: flag index 19 BOOLEAN (AbstractChestedHorse.java:37,
  56-59); NBT `ChestedHorse` (91/109) + `Items` slot-validated list
  (92-102, 111-121). Equip: `mobInteract` 161-187 — food FIRST
  (168-170), `!isTamed → makeMad` + RETURN (172-175), then
  `!hasChest && CHEST item` → `equipChest` (177-180, 189-194: flag +
  sound + consume(1) + createInventory). Sounds: DONKEY_CHEST base
  (201-203), MULE_CHEST (Mule.java:50-53), LLAMA_CHEST (Llama.java:291-
  293) — all 1.0/(0.8,1.2). Anger: DONKEY_ANGRY (Donkey.java:26-29) at
  volume 0.8 (getSoundVolume 419-421) / adult voice (0.8,1.2)
  (getVoicePitch 2457-2459 — tame2 trap 12 adult precedent). Death drop:
  `dropEquipment` 79-86 (hasChest → spawnAtLocation(CHEST) + setChest(false))
  from `dropAllDeathLoot` LivingEntity.java:1649-1660 — OUTSIDE the
  `shouldDropLoot` gate (`!isBaby && MOB_DROPS` — 592-594); `/damage` =
  generic source, no attacker → no XP leg (dropExperience 1662-1666).
- **Caravan**: `LlamaFollowCaravanGoal` (Llama.java:122, speed
  2.0999999046325684): canUse 26-80 (!leashed && !inCaravan → gather
  LLAMA|TRADER_LLAMA within bbox(9,4,9); pass 1 inCaravan &&
  !hasCaravanTail; pass 2 isLeashed && !hasCaravanTail; < 4.0 distSqr →
  false; chain-to-leash depth 8 via `firstIsLeashed` 129-144 — the
  `CARAVAN_LIMIT = 8` constant (16) is declared but the recursion
  hardcodes 8); canContinueToUse 83-107 (676/`distCheckCounter`
  speed-up — never triggers at these distances); stop 110-113; tick
  116-127 (moveTo head + normalize·max(dist−2, 0) unless the leash holder
  is a LeashFenceKnot). Caravan state = plain fields (Llama.java:389-412
  — NO wire surface; position convergence is the ONLY observable). Leash
  attach: `Entity.interact` 2537-2552 (LEAD item + holder-not-Player +
  `canHaveALeashAttachedTo` — Leashable.java:57-59, snap distance 12.0
  (197-199), `canBeLeashed` — Mob.java:1402-1404 `!(instanceof Enemy)`)
  → `setLeashedTo` + **item.lead.tied** (SoundEvents.java:927) +
  shrink(1). The sneak branch (2467-2503) is the re-gather path —
  fixtures interact WITHOUT sneaking. Selector `name=` matches
  `getPlainTextName().equals` (EntitySelectorOptions.java:94-110).
- **Spit**: provocation chain — punch → `HurtByTargetGoal.canUse`
  (timestamp + canAttack; UNIVERSAL_ANGER default FALSE —
  GameRules.java:82) → `Llama.LlamaHurtByTargetGoal` (504-523) →
  `RangedAttackGoal(this, 1.25, 40, 20.0)` (Llama.java:123; ~41-tick
  first shot — proj3 J25 stock-verified) → `performRangedAttack` →
  `spit` (349-366: LlamaSpit + aim `(xd, yd+yo, zd)`, yo =
  sqrt(xd²+zd²)·0.2, speed 1.5, uncertainty 10.0 (443-445) +
  entity.llama.spit 1.0/(0.8,1.2) + **didSpit = true**). Unwind:
  `canContinueToUse` 510-522 (didSpit → reset + false) → `TargetGoal.stop`
  (TargetGoal.java:88-91 `setTarget(null)`) → RangedAttackGoal loses the
  target (nav already stopped at point-blank — RangedAttackGoal.java
  84-86 → `canContinueToUse` fails). `LlamaSpit`: gravity 0.06 (35-37),
  airDrag 0.99 (65-67), tick 40-62 (old-movement advance; discard on
  no-air/water/block — 51-57, 89-95; entity hit does NOT discard —
  pass-through), `onHitEntity` 70-86 (owner instanceof LivingEntity →
  `damageSources().spit(this, owner)` + `hurtServer(..., 1.0F)` —
  EXACTLY 1.0; ownerless → NO damage); Owner NBT via
  `EntityReference.read` = `UUIDUtil.CODEC` int array `[I;a,b,c,d]`
  (Projectile.java:52,117-122; UUIDUtil.java:24-25,64-66); Motion NBT
  (Entity.java:2328 Vec3.CODEC); `canHitEntity` (Projectile.java:368-374
  — owner==null passes); snapTo = setPosRaw (Entity.java:1938-1943 — no
  ground clamp; the y=65 spit spawn is exact). Deterministic trajectory
  (no RNG in flight): tick-3 ray crosses the cow bbox (the arithmetic is
  in the L4 doc block).
- **Wire indices**: Entity 0-7, LivingEntity 8-14 (health 9 — accessor
  default 1.0F, LivingEntity.java:331; constructor sets health = max),
  Mob 15, AgeableMob 16-17, AbstractHorse flags **18** (122; bits TAME
  0x02/BRED 0x08/EATING 0x10/STANDING 0x20/OPEN_MOUTH 0x40 — 123-127),
  then per subclass: Horse typeVariant **19** (Horse.java:44),
  AbstractChestedHorse chest **19** (37), Llama strength **20** / variant
  **21** (74-75). Initial sync = `getNonDefaultValues()`
  (ServerEntity.java:97) — non-default values only (the 0x10/0x02/true/
  10.0 reports all qualify). Equipment wire: ClientboundSetEquipmentPacket
  (slot byte continue-mask + ItemStack OPTIONAL; SADDLE ordinal 7 —
  EquipmentSlot.java:14); tracking-start sends equipment changes
  (ServerEntity.java:353+); equipment NBT map key `equipment`
  (LivingEntity.java:856 — `EntityEquipment.CODEC` unboundedMap
  EquipmentSlot.CODEC × ItemStack.CODEC).
- **Mount/dismount plumbing** (tame2-cited): interact → handleInteract →
  `player.interactOn` → `entity.interact` FIRST (Player.java:811) →
  mobInteract → `doPlayerRide` (519-528: setEating(false) + clearStanding
  + startRiding); shift dismount = Input 0x20 (Input.java:24,36 →
  Player.rideTick 436-443); interact resets shift (handleInteract 2133 —
  tame2 trap 10); player boarding-cooldown exempt (Player.java:845-849 —
  tame2 trap 4/B2).

## Coverage

| ID | Mechanic | Vanilla source | Test (+stock twin) | Boundaries / paths |
| --- | --- | --- | --- | --- |
| H1 | Temper NBT negative: load no-clamp + roll unsatisfiable + failure-ramp arithmetic | AbstractHorse.java:845, 279-284; RunAroundLikeCrazyGoal.java:66-76 | `horse_temper_nbt_negative_never_tames` | `{Temper:-5}`: 2 mount sessions, each: mount evidence + exactly one 6 + ZERO 7 + ejection + tamed bit clear (fresh ×2); session-2 determinism is the clamp-on-load discriminator (0.95^900 ≈ 1e-20) |
| H2 | Temper NBT over-max: guaranteed first roll | same + tameWithName 746-755 | `horse_temper_nbt_over_max_first_roll_tames` | `{Temper:150}`: exactly one 7 + no 6 + no ejection + tamed bit + standing clear + AWAITED 300-tick post-tame quiet + fresh tamed re-read |
| H3 | Ridden jump: saddle gate chain + sound/flag + data>0 boundary + NO impulse | ServerGamePacketListenerImpl.java:2000-2008; AbstractHorse.java:932-941, 1005-1017; Mob.java:925-935; LivingEntity.java:4245-4249; EquipmentSlot tag | `horse_ridden_jump_saddled_gate_and_no_impulse` | equipment packet slot 7 saddle (precondition proof) + tame bit + mount SetPassengers + data=1: entity.horse.jump 0.4/1.0 EXACT + 0x20 set (report + fresh) + 0x20 clear @ standCounter 20 (tame survives) + data=0: silence (positive trigger = the data=1 leg same scenario) + ZERO position change across the mount+jump window — churn-resistant shadow-position comparison, Δ² ≤ 1e-12 (dead onPlayerJump) |
| H4 | Unsaddled control: the gate chain's null branch | Entity.java:3878-3880, 4029-4031; AbstractHorse.java:932-934 | `horse_ridden_jump_unsaddled_control` | no equipment packet ever + fresh flags == 0x02 + mount still works (doPlayerRide ungated) + data=1: zero sounds/zero 0x20 reports/zero position change (churn-resistant comparison) |
| H5 | Eating-flag lifecycle (horse): NBT load + 51-aiStep clear | AbstractHorse.java:843, 574-583, 134, 603-605 | `horse_eating_haystack_flag_lifecycle` | first index-18 report == Byte(0x10) exactly; first cleared report == 0x00 exactly within [summon+40, summon+65]; fresh read clear |
| H6 | Jump-strength attribute bases (console supplier read + natural wire bundle) | AttributeMap.java:50-54, 66-76; ServerEntity.java:345-352; Horse.java:53-64, 984-986; SummonCommand.java:41-46; AttributeCommand.java:97-125; Attributes.java:30; AbstractHorse.java:405-407; AbstractChestedHorse.java:61-63 | `equine_jump_strength_attribute_sync` | horse{} console base == 0.7 ±1e-6; donkey{} == 0.5; llama{} == 0.5; NATURAL (no-NBT, finalize-materialized) horse WIRE bundle jump_strength ∈ [0.4, 1.0) (the top edge is ~1e-15 double-rounding at sum→3.0 — the wire carries DOUBLE, ClientboundUpdateAttributesPacket.java:64 — disclosed). Round-1 redesign: idle NBT summons have no instances → empty pairing bundle → console supplier fallback is the source-true surface (refutation 4) |
| C1 | Chested jump sounds + llama saddle-tag gate | Donkey.java:52-55; Mule.java:45-48; can_equip_saddle.json; Equippable.java:113-115 | `chested_jump_sound_matrix_and_llama_saddle_gate` | donkey: entity.donkey.jump 0.4/1.0 + no horse.jump + 0x20 set/clear; mule: entity.mule.jump + exclusions + 0x20; llama: equipment packet DOES carry the saddle (precondition) + data=1 → ZERO jump sounds (any name) + ZERO 0x20; shift dismounts between phases |
| C2 | Chest equip: tamed gate + species sounds + consumption | AbstractChestedHorse.java:161-194, 201-203; Mule.java:50-53; Llama.java:291-293; Donkey.java:26-29 | `chest_equip_tamed_gate_and_species_sounds` | tamed donkey/mule/llama: species chest sound 1.0/(0.8,1.2) + index-19 True + slot 36 count 4→3→2→1 (fresh refresh reads); untamed donkey: entity.donkey.angry 0.8/(0.8,1.2) + 0x20 set (positive trigger) + NO index-19 true + count UNCHANGED |
| C3 | Chest-block death drop (code path) | AbstractChestedHorse.java:79-86; LivingEntity.java:1649-1660, 592-594; DamageCommand.java:27-43 | `chested_donkey_chest_block_drop_on_death` | `{ChestedHorse:true}` precondition index-19 True; /damage 100 → exactly ONE chest-named ItemEntity + donkey RemoveEntities (leather 0-2 co-emission ignored by name filter) |
| L1 | Eating-flag negative (llama): canEatGrass FALSE gates the clear leg | Llama.java:433-435; AbstractHorse.java:574, 579-582 | `llama_eating_haystack_flag_never_clears` | first report == Byte(0x10); AWAITED 120-tick window: NO cleared report; fresh read still 0x10 (the H5/L1 pair discriminates the gate) |
| L2 | Caravan chain: leash + join gates + follow convergence + join-target discriminator | LlamaFollowCaravanGoal.java:26-144; Llama.java:78-79, 389-412; Entity.java:2537-2552; Leashable.java:57-59, 197-199; Mob.java:1402-1404 | `llama_caravan_chain_follows_leashed_head` | leash: item.lead.tied 1.0/1.0 + lead consumed (2→1); f1 joins (start d0 ≥ 4.5) → converges ≤ 2.75 within 300 ticks + moved ≥ 2.0; f2 joins BEHIND f1 from the SHORT approach (e0 ≈ 3.3 — the source canUse gate is ≥ 2.0, LlamaFollowCaravanGoal.java:69-70; the long approach ≈ 5.4 stalls deterministically at ≈ 3.27 — OQ-3) → converges ≤ 2.75 of f1 + closure ≥ 0.5 (scaled self-navigation bound) + join-target discriminator f2→head ≥ 3.5 (f2 converged to f1's FAR side — a head-joiner would sit ~2.0-2.4 from the head); head anchor stable ≤ 1.0 (convergence is provably the followers'); CustomName = BARE-content form `CustomName:"taxeq_head"` (round-1 lesson: the JSON-quoted content form renders the name WITH quotes — the f1 broadcast `Summoned new "taxeq_f1"` proved it — so `name=` matching failed; the bare form is the verified precedent: edge_sync_meta index-2 wire "Alice" + edge_cmds_selectors `name=`) |
| L3 | Single-spit unwind (didSpit) | Llama.java:349-366, 504-523; TargetGoal.java:88-91; RangedAttackGoal.java:84-103; GameRules.java:82 | `angered_llama_spits_exactly_once` | punch → player_attack DamageEvent (positive trigger) → FULL 150-tick window: exactly ONE llama_spit AddEntity + exactly ONE entity.llama.spit (a dropped didSpit/reset allows a second at ~81 ticks — in-window) |
| L4 | Spit hit damage POSITIVE (owner gate opens) | LlamaSpit.java:70-86; Projectile.java:52, 92-94, 117-122, 368-374; UUIDUtil.java:24-25, 64-66; DamageSources.java:220 | `llama_spit_owner_hit_deals_one` | deterministic Motion-[0,0,-1] trajectory (tick-3 crossing — doc-block arithmetic); DamageEvent source_type == synced spit index + cause == owner entity id + direct == spit id; health H0 → H0−1.0 EXACT (±1e-4) |
| L5 | Spit hit NEGATIVE (ownerless: no damage, pass-through, terminal) | LlamaSpit.java:70-86, 51-57, 89-95; Projectile.java:368-374 | `llama_spit_ownerless_hit_deals_nothing` | same geometry, NO Owner key: ZERO spit DamageEvent + health UNCHANGED + spit REMOVED within 30 ticks (travel evidence); the L4/L5 A/B isolates the gate |
| U1 | Owner-NBT int-array layout self-check | UUIDUtil.java:24-25, 64-66 | `edge_tax_equine_uuid_nbt_roundtrip` (pure unit) | encode/decode round-trip incl. the Java `(int)(long)` narrowing wrap of the two low words |

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed on SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_tax_equine-01 | MISSING (setup mask — the ENT-edge_tame2-01 class) — **SUPERSEDED for the 11 U7-in-scope rows by U7 UNMASK STATUS; remains the uniform-mask record for the out-of-scope chested C1-C3 + U1 rows** | all 14 SmolMC tests | horse/llama/donkey/mule/llama_spit summonable + the whole contract above | (original slice, 2026-12-13) `MobKind::from_name` → None → `commands.summon.failed` → the cmd helper panics at the FIRST equine summon. **U7 (2026-12-20): horse/llama/llama_spit now summon (39-kind roster) — the uniform mask self-dissolved; the 11 in-scope rows re-classify to 8 setup-mask (per-row fixture surfaces) + 2 genuine defect reds (ENT-edge_tax_equine-02/-03 below) + 1 green (L5).** | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_equine` |
| ENT-edge_tax_equine-02 | MISSING (genuine defect red — U7) | `angered_llama_spits_exactly_once` (L3) | An angered llama spits EXACTLY ONCE per provocation (Llama.java:349-366, 504-523; `didSpit` → LlamaHurtByTargetGoal.canContinueToUse false → TargetGoal.stop) | The punch landed (player_attack DamageEvent observed) and the FULL 150-tick window ran, but `llama_spit AddEntities = []` — no llama spit retaliation is simulated (no LlamaHurtByTargetGoal/RangedAttackMob, no spit spawn from an angered llama). | `vanilla_likeness::entities::edge_tax_equine_llama::angered_llama_spits_exactly_once` |
| ENT-edge_tax_equine-03 | MISSING (genuine defect red — U7) | `llama_spit_owner_hit_deals_one` (L4) | An owned spit hit deals 1.0F with the OWNER as causing entity (LlamaSpit.java:70-86; `Projectile.getOwner` Projectile.java:92-94 resolves ANY entity UUID through the level) | `sim_spawn_hurting` (entities.rs:678-684) resolves the Owner UUID ONLY against `mobs.entities` (inert blaze/zombie owners) — a PLAYER never appears there → `owner = None` → the owner gate (entities.rs:3103) fails → NO DamageEvent. The spit flies THROUGH the cow bbox (t6 probe [4.0, 64.82, 0.53]) with unchanged health. | `vanilla_likeness::entities::edge_tax_equine_llama::llama_spit_owner_hit_deals_one` |

## Run results

### SmolMC shard — round 1 (2026-12-13, pre-L4-fix bytes)

Command: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_equine`
(log `edge_tax_equine_smol1.log`, exit **101**).
Result line: `test result: FAILED. 1 passed; 14 failed; 14 ignored; 0
measured; 15246 filtered out; finished in 0.58s` — the 1 pass is the
pure unit test `edge_tax_equine_uuid_nbt_roundtrip`; all 14 dual SmolMC
legs are DESIGNED-RED SETUP MASKS (never weakened, never omitted):

| Leg | Mask (observed vanilla-key reply) | Mask point |
| --- | --- | --- |
| H1 `horse_temper_nbt_negative_never_tames` | `commands.summon.failed` | first `/summon minecraft:horse {Temper:-5}` |
| H2 `horse_temper_nbt_over_max_first_roll_tames` | `commands.summon.failed` | first `/summon minecraft:horse {Temper:150}` |
| H3 `horse_ridden_jump_saddled_gate_and_no_impulse` | `commands.summon.failed` | first saddled-horse summon |
| H4 `horse_ridden_jump_unsaddled_control` | `commands.summon.failed` | first unsaddled-horse summon |
| H5 `horse_eating_haystack_flag_lifecycle` | `commands.summon.failed` | first `{EatingHaystack:true}` horse summon |
| H6 `equine_jump_strength_attribute_sync` | `commands.summon.failed` | first horse{} summon |
| C1 `chested_jump_sound_matrix_and_llama_saddle_gate` | `commands.summon.failed` | first chested-donkey summon |
| C2 `chest_equip_tamed_gate_and_species_sounds` | `commands.summon.failed` | first tamed-donkey summon |
| C3 `chested_donkey_chest_block_drop_on_death` | `commands.summon.failed` | first `{ChestedHorse:true}` donkey summon |
| L1 `llama_eating_haystack_flag_never_clears` | `commands.summon.failed` | first llama summon |
| L2 `llama_caravan_chain_follows_leashed_head` | `commands.summon.failed` | first head-llama summon |
| L3 `angered_llama_spits_exactly_once` | `commands.summon.failed` | first llama summon |
| L4 `llama_spit_owner_hit_deals_one` | round 1: `parsing.expected[]]` (fixture defect — see surface section; cow leg succeeds first); round 2: `commands.summon.failed` (CONFIRMED — the corrected `[I;a,b,c,d]` Owner tag parses, the unknown-kind check is the reject point) | llama_spit summon |
| L5 `llama_spit_ownerless_hit_deals_nothing` | `commands.summon.failed` | llama_spit summon (cow leg succeeds first) |

Summon-attempt census (round 1): horse ×6, donkey ×3, llama ×3,
llama_spit ×2 = 14 legs, each masked at its first equine/spit summon.

### SmolMC shard — round 2 (2026-12-13, post-fix bytes, log `edge_tax_equine_smol2.log`, exit **101**)

Result line: `test result: FAILED. 1 passed; 14 failed; 14 ignored; 0
measured; 15246 filtered out; finished in 0.54s` — **14/14 UNIFORM
`commands.summon.failed`** (the round-1 L4 `parsing.expected[]]` mask is
gone: the corrected Owner tag parses and the unknown-kind check is the
reject point), unit test green. No rebuild (binary fresh).

### SmolMC shard — round 3 (2026-12-13, FINAL staged bytes, log `edge_tax_equine_smol3.log`, exit **101**)

Result line: `test result: FAILED. 1 passed; 14 failed; 14 ignored; 0
measured; 15246 filtered out; finished in 0.61s` — **14/14 UNIFORM
`commands.summon.failed`** (mask census: 14 × `commands.summon.failed`),
unit test green. This run compiled the FINAL staged bytes (post the L2
doc-block edit), so the SmolMC evidence is byte-exact with the staging
mirror. Classification unchanged: every dual SmolMC leg is a DESIGNED-RED
SETUP MASK — the production surface rejects the first equine/spit summon
with `commands.summon.failed`; the classification is the production-surface
finding, never a test defect (F18 discipline: masks are recorded per row,
never omitted or weakened).

### Stock witnesses — round 1 (2026-12-13, log `edge_tax_equine_stock1.log`, exit 101)

Command: `test.sh vanilla_likeness::entities::edge_tax_equine -- --ignored
--test-threads=1` (single thread — long exact-tick witnesses). Result:
`test result: FAILED. 7 passed; 7 failed; 0 ignored; 15261 filtered out;
finished in 260.10s`.

**Green (7)**: H1 `horse_temper_nbt_negative_never_tames` (the temper
contract + the session-2 determinism discriminator), H2
`horse_temper_nbt_over_max_first_roll_tames`, H4
`horse_ridden_jump_unsaddled_control` (the gate's null branch), H5
`horse_eating_haystack_flag_lifecycle` (the 51-aiStep clear), C2
`chest_equip_tamed_gate_and_species_sounds`, C3
`chested_donkey_chest_block_drop_on_death`, L1
`llama_eating_haystack_flag_never_clears` (the canEatGrass gate).

**Red (7) — every one root-caused in `unz/`, fixed to source truth, never
weakened:**

| Test | Observed | Root cause (source) | Fix |
| --- | --- | --- | --- |
| C1 | `vanilla sound_event registry has no entry "entity.llama.jump"` (vanilla.rs:17 panic) | the silence check resolved a NON-EXISTENT sound name — `entity.llama.jump` is not in SoundEvents (the llama's inherited `entity.horse.jump` path is unreachable) | raw inline-name scan `jump_sound_names` (catches any `.jump` name + the 3 existing registry ids) — no registry lookup |
| H3 | fresh flags read `0b10` (no 0x20) although the window reports contained 0x20 SET | unresolved at fix time — the shadow update is synchronous (harness `record` applies before push — mod.rs:432-440) and no source clear path fits <20 ticks; a 0x02 follow-up report within the window is the only consistent theory | persistent event-tail dump added to the failure message (the round-2 re-run discriminates); the source chain (setStanding 20 → tick() :615-617 expiry) is unchanged |
| H6 | `packet attributes: [26]` — no jump_strength in the idle horse's UpdateAttributes | PREMISE REFUTED: lazy attribute instances (AttributeMap.java:50-54) → empty pairing bundle for idle NBT summons; `[26]` = the removeFrost MOVEMENT_SPEED dirty sync (attr_base 1-packet class) | REDESIGNED: console `/attribute ... base get` supplier-fallback reads (rows 1-3) + wire bundle for the natural horse (row 4) — refutation 4 |
| L2 | `no console line ... within 20s`; console showed `No entity was found` | the JSON-quoted CustomName content form rendered the name WITH quotes (the f1 broadcast `Summoned new "taxeq_f1"` proved it) → `getPlainTextName().equals("taxeq_head")` never matched; the BrokenPipe/PoisonError tracebacks are POST-panic teardown noise (the reader thread died on the poisoned mutex after the wait_line timeout) | bare-content CustomName form ×3 (the verified precedent: edge_sync_meta + edge_cmds_selectors) |
| L3 | `the synced damage_type registry carries minecraft:player_attack` — None | registry entries are FULLY QUALIFIED (harness/mod.rs:339-345 position-matches synced names; every established slice uses `minecraft:<entry>`) | `"minecraft:player_attack"` |
| L4 | vanilla replied `argument.literal.incorrect[u|U]` | the all-semicolon `Owner:[I;a;b;c;d]` form is invalid SNBT on VANILLA too (SnbtGrammar.java:638 comma-separated entries; StringTagVisitor.java:71-85 prints `[I;a,b,c,d]`) — the round-1 SmolMC `parsing.expected[]]` mask had the SAME root cause | `uuid_nbt_ints` emits `[I;a,b,c,d]` (revision 1) + the registry name fix |
| L5 | `the synced damage_type registry carries minecraft:spit` — None | same bare-name issue as L3 | `"minecraft:spit"` |

### Stock witnesses — round 2 (2026-12-13, log `edge_tax_equine_stock2.log`, exit 101)

`test result: FAILED. 11 passed; 3 failed; 0 ignored; 15261 filtered out;
finished in 277.51s`. **Confirmed fixes**: C1 (raw jump scan), H6 (the
redesign — console supplier reads + the natural-horse wire bundle), L3
(registry name), L4 (the `[I;a,b,c,d]` Owner tag — vanilla accepted it
and the hit-damage contract passed), L5 (registry name). Three failures,
each root-caused:

| Test | Observed | Root cause | Fix (revision 3) |
| --- | --- | --- | --- |
| H3 | fresh flags `0b10` again — but the event-tail dump was BURIED under chunk spam (`t78 ForgetChunk/Chunk` churn in the window) | unresolved — the dump needs filtering; the synchronous-shadow analysis stands (a 0x02 report followed the 0x20 one, or the 0x22 update was dropped while the tracking entry was momentarily absent — `apply` skips `get_mut` misses silently — harness/mod.rs:1702-1708) | the failure dump now filters Chunk/ForgetChunk/ChunkBatch* — the round-3 run discriminates |
| H4 | `the unsaddled horse does not move` — a position packet appeared in the window (round 1 was GREEN — same bytes) | CHUNK-CHURN class: a tracking restart re-sends the position (EntityPositionSync) at the SAME spot — the packet-class check is churn-fragile | churn-resistant SHADOW-POSITION comparison (Δ² ≤ 1e-12 across the window — a re-sync at the same spot passes; any real movement ≥ (1/4096)² fails) |
| L2 | f1 converged (the CustomName fix worked — the head/f1 reads passed), but f2 stalled at e = 3.27 from f1 after 300 ticks on flat terrain | unresolved — the source says f2 joins f1 (pass 1: inCaravan && !hasCaravanTail; joinCaravan chains each follower to its DIRECT predecessor; tick moves toward getCaravanHead()) | failure-path diagnostics: f2→head / f1→head / f2→f1 distances (f2→head ≈ 2.0 ⇒ a join-target inversion; both large ⇒ stalled/never joined) |

**Chunk-churn note (harness observation)**: the round-2 H3 window carried
`ForgetChunk`/`Chunk` packets for chunks ~100 blocks out (view-distance
streaming spilling into the test window). Tracking restarts re-send the
position and metadata — every position/flag assertion in this slice is
now churn-resistant (position comparison; `.any()` window reports), and
the H3 dump filters the spam.

### Stock witnesses — rounds 3-6 (the path to 14/14)

- **Round 3** (revision 3 bytes, log `edge_tax_equine_stock3.log`, exit
  101): `12 passed; 2 failed` — H4's churn-resistant position comparison
  CONFIRMED; H3 (fresh flags `0b10` — the dump was then buried under
  chunk spam) and L2 (f2 stalled at 3.2702033715613172 — the first
  byte-identical repetition) remained.
- **Round 4** (log `edge_tax_equine_stock4.log`, exit 101): same two —
  but the extended H3 dump decoded the timing (mount+jump+sound+0x22 in
  ONE packet batch; the clear at +2-3 game ticks) and the L2 absolute
  positions (head exactly (6.00, 2.00); f1 (8.36, 2.51); f2 frozen at
  (9.55, 5.55) — the e value byte-identical across rounds 2-4).
- **Round 5** (revision 4 bytes, log `edge_tax_equine_stock5.log`, exit
  101): `13 passed; 1 failed` — **H3 GREEN** (the tight fresh read at
  zero world ticks after the sound batch). The L2 trajectory probe
  decoded the stall: f2 traveled ~2.5 blocks over ~20 ticks toward the
  HEAD direction, then froze for 280 ticks.
- **Probes** (single-witness runs, logs `edge_tax_equine_l2probe1-3`):
  probe 1 confirmed the freeze with absolute positions; probe 2 (f2 at
  the SHORT approach e0 ≈ 3.31 — the source canUse gate is ≥ 2.0, not
  my arbitrary ≥ 4.0) showed **f2 CONVERGES (e1 = 2.397)** — the stall
  is approach-length-specific (OQ-3); probe 3 (the final f2 leg:
  convergence + scaled closure + join-target discriminator) GREEN.
- **Round 6 — FINAL** (revision 5 bytes, log `edge_tax_equine_stock6.log`,
  exit **0**): `test result: ok. 14 passed; 0 failed; 0 ignored; 15261
  filtered out; finished in 265.95s` — **14/14 STOCK WITNESSES GREEN**.

- **Round 7 — FINAL BYTES CONFIRMATION** (the exact staged bytes, post
  the L2 comment-only edit, log `edge_tax_equine_stock7.log`, exit
  **0**): `test result: ok. 14 passed; 0 failed; 0 ignored; 15261
  filtered out; finished in 260.82s` — 14/14, byte-exact with the
  staging mirror.
- **Round 8 — GATE-1 FIX-ROUND CONFIRMATION** (the post-C-1..C-9 bytes,
  log `edge_tax_equine_stock8.log`, exit **0**): `test result: ok.
  14 passed; 0 failed; 0 ignored; 15261 filtered out; finished in
  255.01s` — 14/14, byte-exact with the post-fix staging mirror. The
  two assertion-message STRING edits (C-4 ×2) change failure-message
  bytes only, never assertion logic; the mutation needles are unaffected
  (re-verified: 18/18 anchors unique + 18/18 needles live on the final
  bytes). The SmolMC shard re-ran on the same bytes (round 4, log
  `edge_tax_equine_smol4.log`, exit 101): 14/14 UNIFORM
  `commands.summon.failed` + unit green — the mask classification is
  unchanged.

(Round 6's binary predates the L2 in-code doc-block comment edit by
minutes — comment-only bytes, zero codegen impact; round 7 removes the
last difference: the stock evidence is now byte-exact with the staged
bytes.)

## Mutation / negative validation

**Methodology** (per the drops2/G5/G7 protocol): throwaway copy
`${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-equine-mut` (rsync minus `target/`, byte-synced to
the authoring bytes before each round); 18 mutants — one+ per assertion
family (`edge_tax_equine_mut_table.py`: m01-m02 temper roll windows,
m03-m04 H3 jump-sound volume + dead-impulse, m05 unsaddled-gate silence,
m06 eating-clear window, m07/m18 attribute-base + natural-wire-range,
m08-m09 species-sound override + llama saddle-tag gate, m10-m11 chest
tamed-gate + drop count, m12 canEatGrass-negative, m13 caravan
convergence bound, m14 single-spit unwind, m15 spit damage value,
m16 ownerless-negative, m17 Owner-NBT layout — pure unit). All mutants
are discriminated on the STOCK witness side: every dual's SmolMC leg is
the uniform `commands.summon.failed` setup mask, so a SmolMC run cannot
isolate assertion sensitivity. Protocol: apply (anchor uniqueness ×1
enforced in the table) → build → run the EXACT witness (full-path
filter; `--ignored --test-threads=1` for the 17 dual stock twins, plain
for the m17 unit) → judge (NO-TEST-MATCH guard: exactly one test must
have run; KILLED = rc≠0 + `panicked at` + needle + `FAILED. 0 passed;
1 failed`; the needle is NEVER echoed into the log header — the command
line carries only the filter, so the grep is a real discriminator) →
restore (pristine copy + cmp + touch).

### Round 1 (INVALID — tooling, archived to `mutation_round1_buildfail/`)

All 17 runs died at the BUILD step (zero tests ran — INVALID-NO-TEST-RAN,
never counted as SURVIVED). Three independent defects, all root-caused:

1. **Corrupted registry extraction in the MUT copy** — `cc-1.10.0` was
   missing its 4 nested `src/target/` modules (`apple.rs`,
   `generated.rs`, `llvm.rs`, `parser.rs`) → E0583 module-not-found +
   E0599 cascades. A registry-wide file-count scan (AUTH vs MUT, 104
   crates) proved cc was the ONLY corrupted crate; the `.crate` cache was
   intact, so the extraction was dropped and cargo re-extracted it
   (verified: a full `cargo check --tests` prebuild, exit 0, 46.7s).
2. **Judge double-`.log` suffix** — the driver passed a logname that
   already ended in `.log`; judge appended it again → FileNotFoundError
   on every verdict (the verdict lines never printed; the table stayed
   empty). Fixed by normalizing the logname in judge.
3. **Loop missing m18** — the driver enumerated m01-m17 only. Fixed.

### Round 2 (VALID — `edge_tax_equine_mutations.log`, 12:59:44 → 13:10:21)

**18/18 KILLED**, every verdict rc=101 with the mutant-specific panic +
needle + `FAILED. 0 passed; 1 failed` (verdict table:
`edge_tax_equine_mut_table.txt`; per-mutant logs:
`edge_tax_equine_mut_m01..m18.log`). Spot-checked evidence: m01 panics
on the temper roll-count assertion (`emits exactly one EntityEvent 6`,
left: 1 / right: 2 — the mutant's two-6 expectation vs the observed
single roll); m17 panics on the roundtrip `assert_eq!` with rustc's
default ``assertion `left == right` failed`` message (the needle was
verified present in the toolchain's actual output format before the
round). After the round, the MUT copy is byte-identical to pristine on
all four staged `.rs` files (cmp-OK ×4) — no mutant residue.

**Zero SURVIVED, zero INVALID** — every assertion family in the slice is
demonstrably sensitive to its source-derived value.

(Provenance note — CORRECTED in the gate-1 fix round: the artifact
`edge_tax_equine_mut_table.txt` currently holds EXACTLY 18 lines —
this valid round's KILLED verdicts, consistent with
`edge_tax_equine_mutations.log` (round 1 invalid/build-failed + round 2
valid). An earlier authoring snapshot of the table was observed to hold
36 lines — two runs whose 18 verdicts were byte-identical (a
reproducibility signal) — but that earlier artifact was subsequently
reset and is NOT preserved; the previous revision of this doc claimed
the 36-line state, which no longer matches the bytes. This note is
corrected to the current 18-line bytes.)


## Not yet covered (investigated or known, no test)

- **Idle-NBT-summon WIRE sync of JUMP_STRENGTH** — round-1 refutation 4:
  an idle NBT summon has no attribute instances → the tracking-start
  pairing bundle is empty → jump_strength never rides the wire until
  something reads it (lazy `computeIfAbsent` — AttributeMap.java:50-54;
  the only idle-sync packet is the removeFrost MOVEMENT_SPEED dirty
  sync — the `attr_base` 1-packet class). The syncable property is
  pinned by H6's natural-horse wire bundle instead (finalize
  materialization → non-empty bundle). A deterministic reader trigger
  for an NBT summon (e.g. the dead `onPlayerJump` path) does not exist
  in this build — recorded, not asserted.

- **Horse/donkey/mule/llama AMBIENT sound variants** — the `edge_sounds`
  (G16) family gap: that slice covered cow/pig ambient/cadence/step; the
  equine ambient registries (entity.horse.idle etc. + the
  `getAmbientSoundInterval` 400 override — AbstractHorse.java:424-426)
  are NOT asserted anywhere (grep-verified). Named future owner: the
  edge_sounds follow-up (G16 family). Not owned here (sound-variant
  selection is that slice's subject; this slice owns ACTION sounds only).
- **Horse variant WRAP semantics on breeding inheritance** — `Variant.BY_ID`
  uses `OutOfBoundsStrategy.WRAP` (Variant.java) while the wire value is
  raw (edge_spawn_nbt pins 1030/99999 pass-through): a `{Variant:7}`
  parent's `getVariant()` (Horse.java:96-98) wraps to WHITE(0), so a
  breeding offspring would inherit the WRAPPED id — observable only
  through the breeding rig (offspring index-19). Owner: a breeding-variant
  follow-up (breed2's contract territory); recorded, not asserted.
- **Llama chest inventory SIZE scaling** (strength columns × 3 slots —
  Llama.java:296-298, AbstractMountInventoryMenu.java:91-93) —
  menu-open-only observable (secondary-use inventory; the harness
  interact writes `usingSecondaryAction = false` — tame2 trap 10; the
  OPEN_INVENTORY player-command action targets the VEHICLE only —
  ServerGamePacketListenerImpl.java:2018-2024). Source-traced, not
  asserted.
- **LeashFenceKnot caravan exemption** (LlamaFollowCaravanGoal.java:118 —
  a knot-headed caravan does NOT follow) — needs a fence-knot fixture
  (knot creation = lead-on-fence interaction — Entity.java:2505 area);
  the WanderingTrader/leash family owns the knot surface (tame2
  deferral). Recorded, not asserted.
- **The dead jump-impulse code** (`onPlayerJump`/
  `getPlayerJumpPendingScale` — no caller this build): H3 pins the
  ABSENCE of the impulse (no position packets); the dead methods
  themselves have no observable surface.
- **Trader-llama caravan head** — the natural caravan head is a
  WanderingTrader-leashed trader llama; L2 uses a plain NoAI llama head
  (the goal's pass-2 accepts ANY leashed llama — LlamaFollowCaravanGoal.
  java:57). The WanderingTrader fixture stays with the leash family.
- **Skeleton-horse jump** — untamed skeleton horse: `mobInteract`
  returns PASS while untamed (SkeletonHorse.java:176-177 — tame2
  R-5) → no mount → no jump path; a `{Tame:1b}` NBT skeleton horse WOULD
  reach the jump path (it IS in can_equip_saddle) — same gate chain as
  H3, no distinct branch. Recorded.
- **Zombie-horse jump** — in can_equip_saddle; the tame2 zombie fixture
  family exists; the jump chain is type-independent (H3 pins it for
  horse). Recorded, not re-pinned.

## Open questions

- OQ-1: none — every asserted value was traced to `unz/` (the mechanism
  inventory above). The RNG surfaces (roll timing, spit aim, leather
  count) are asserted only via bounded invariants/windows, and the two
  deterministic extremes (temper step function, spit trajectory) are
  exact.
- **OQ-3 (L2 — caravan follower long-approach stall)**: with f2 starting
  e0 ≈ 5.4 from f1, f2 traveled ~2.5 blocks over ~20 ticks (trajectory:
  e0→3.88→3.27) and then FROZE deterministically at e = 3.2702033715613172
  (byte-identical across rounds 2-5 — fixed seed) for the remaining 280
  ticks — a movement direction closer to the HEAD than to f1, and a stop
  1.27 (= its own delta) short of the 2.0 target. The source model says
  f2 joins f1 (pass 1 — LlamaFollowCaravanGoal.java:42-52; the canUse
  trace is exhaustive: getEntities finds f1 within the bbox, e0² ≥ 16
  passes the gate, firstIsLeashed(f1, 1) passes) and converges — the
  observed behavior does not match, and the caravan state is plain fields
  (Llama.java:78-79 — NOT saved, NOT wire-visible), so the join cannot be
  probed directly. From the SHORT approach (e0 ≈ 3.31 — probe 2/3) f2
  CONVERGES (e1 = 2.397) — the stall is approach-length-specific. Both
  followers stop ~0.4 short of their 2.0 targets (f1: 2.413, f2: 2.397 —
  a consistent arrival shortfall, mechanism unidentified). The f2 leg
  therefore uses the source-true gate (≥ 2.0 + margin) with a scaled
  closure bound and a join-target discriminator (f2→head ≥ 3.5 — f2
  converged to f1's far side, not the head). Unresolved — flagged for a
  server-side probe.
- **OQ-2 (H3 — standing-flag clear timing)**: the wire contract pins
  set → clear (0x22 report, then a 0x02 report with TAME surviving),
  but the OBSERVED clear lands +2-3 game ticks after the jump — NOT the
  `standCounter = 20` expiry model (AbstractHorse.java:716-720,
  615-617). Every source clear path is EXCLUDED for that window: tick()
  needs 20 decrements (only ~3 elapsed); `doPlayerRide` (:521) is gated
  by `!isVehicle()` (a second interact while riding falls to the
  no-op `super.mobInteract`) and no second interact exists; no
  RemoveEntities/AddEntity (re-pairing) in the window;
  `SynchedEntityData.set` dirties on change only
  (SynchedEntityData.java:65-75). The clear is deterministic (rounds
  3-4) and invisible in the available decompiled sources — possibly a
  ridden-state flag cleanup outside the unz/ snapshot. H3 pins the
  OBSERVED lifecycle (tight fresh read at zero ticks; clear within the
  25-tick window; TAME surviving) and does NOT assert the 20-tick
  duration. Unresolved — flagged for a stock-server-side probe.

## Harness issues and requests

None — the slice uses the existing surface (`dual!`, `summon_wait_frac`,
`pen2`/`rig`, `await_event(_bulk)`, `bulk_steps`, `sounds_named`,
`paired_meta`-style collectors re-implemented locally in
`edge_tax_equine_support`, `data_pos3`, `slot`/`inventory`/`refresh_inventory`,
`out::player_command` with the locally-declared START_RIDING_JUMP=3
ordinal constant — the shared builder takes the raw action ordinal).

## Revision trail

- **Revision 8 (micro-correction round — R-1/R-2)**: the gate-1
  re-audit returned GATE-1 VALIDATED (RA-1..RA-6 all ACCEPT, blocking
  set EMPTY — automated review) with two non-blocking residuals; the
  coordinator ruled FIX both. **C-10 (R-1)**: the three STALE Mule.java
  citations in `edge_tax_equine_chested.rs` — :41 comment and :318
  comment (`41-44`→`45-48`, `46-49`→`50-53`) + the :225 FAILURE-MESSAGE
  STRING (`41-44`→`45-48`) — corrected to the source truth re-verified
  this round against `unz/…/equine/Mule.java` (playJumpSound :45-48,
  MULE_JUMP :47; playChestEquipsSound :50-53, MULE_CHEST :52; the stale
  `:41-44` spans getHurtSound's return block, `:46-49` spans inside
  playJumpSound). These 3 sites were NOT in the gate-1 C-2 list (a
  reviewer enumeration gap — the file was deliberately left
  byte-identical at gate-1 for hash/needle stability). All three edits
  are same-character-count → NO line shift: the m08-m11 needle anchor
  lines (RA-3 map :162/:290/:471/:616) verified byte-identical + unique
  post-edit, and all 18 table anchors re-verified unique. The :225
  string literal is disclosed as compiled-bytes (C-4 precedent): the
  assertion CONDITION bytes around it are unchanged (diff context
  proves it). **C-11 (R-2)**: the STATUS bullet corrected to cite
  round 8 (+ smol4) as the final-bytes confirmation, with round 7
  attributed correctly as a real green run on the revision-6 PRE-fix
  bytes. Confirmation re-run per the fix-round standard (chested.rs
  touched, one site a string): the 3 chested stock scenarios on the
  final bytes — `edge_tax_equine_chested_confirm.log`, **3/3 GREEN
  exit 0, 61.67s**. Neutrality proof: `edge_tax_equine_micro_neutrality.log`
  (exactly 3 changed lines: 2 comments + 1 message string; 633 lines
  before == after). rustfmt FMT_CLEAN on chested.rs (persisted in
  `edge_tax_equine_fixround_fmt.log`). No other file touched.
- **Revision 7 (gate-1 correction round)**: applied the gate-1
  validator's residual corrections C-1..C-9 (VALIDATION_EQUINE_GATE1.md
  §2 R8 — automated review, fresh non-author session; verdict
  ACCEPT_WITH_RESIDUALS, blocking set EMPTY). C-1 MANDATORY: the
  attr_base disclosure corrected to the 90-species reality (the
  generated matrix DOES carry equine jump_strength rows — verified at
  the exact attr_base_rows.rs lines — but NO executed witness reads
  them: ATTR_DISPLAY is 4 attributes, so H6 is the FIRST executed pin)
  in BOTH the doc bullet (validator text verbatim) and the horse.rs
  LIMITS block (validator text verbatim + a subject bridge restoring
  the idle-NBT sentence whose subject lived on a replaced line). C-2:
  Mule.java citations re-verified against unz/ (MULE_JUMP :45-48,
  MULE_CHEST :50-53 — the old citations were off by exactly 4) in the
  four listed places PLUS TWO more the list missed (this doc's
  coverage-table C1/C2 rows — disclosed). C-3: the "{Tame:1b} hard
  precondition of every jump row" claim corrected — the base gate
  (AbstractHorse :255-257) binds donkey/mule only; Horse (:237-240) /
  SkeletonHorse (:181-183) override canUseSlot → unconditional true
  (grep-verified: no Donkey/Mule override). C-4: the caravan < 4.0
  gate citation :72-73 → :69-70 (×4 — TWO of them are assertion-message
  STRINGS, message-only changes, no logic). C-5: the mut_table
  provenance note corrected to the ACTUAL 18-line artifact (the
  36-line state was reset and is not preserved — no fabricated claim).
  C-6: the smol2 quote corrected to the log's actual "15246 filtered
  out". C-7: the L2 closure-floor satisfiability note added (the ≥ 0.5
  floor jointly requires e0 ≥ 3.25 under the 2.75 bound; the fixture's
  deterministic e0 ≈ 3.31 supplies it; no live risk). C-8: the H6
  precision claim corrected — the wire carries DOUBLE
  (ClientboundUpdateAttributesPacket.java:64), the real top edge is
  ~1e-15 double-rounding at sum→3.0 (not "f32 widening ~1e-21"). C-9:
  the standing-decrement labels aiStep → tick() (×4 — the decrement is
  in tick() :608-672; aiStep is :560-590 and its eating-block refs are
  untouched). All changes are comment/doc/message-string level — ZERO
  assertion-logic change; confirmation re-runs on the final bytes:
  stock round 8 (14/14 GREEN, exit 0, `edge_tax_equine_stock8.log`) +
  SmolMC shard round 4 (14/14 uniform masks + unit green, exit 101,
  `edge_tax_equine_smol4.log`).
- **Revision 6 (final — mutation round + confirmation)**: mutation round
  VALID: 18/18 KILLED (round 1 invalidated by three tooling defects —
  corrupted `cc-1.10.0` registry extraction in the MUT copy, judge
  double-`.log`, loop missing m18 — all fixed and archived). SmolMC
  shard round 3 documented (final staged bytes, 14/14 uniform masks).
  Stock confirmation round 7 on the exact staged bytes (post the L2
  comment-only edit). No assertion changes in this revision — evidence
  and documentation only.
- **Revision 5 (post-stock-round-5 + probes)**: H3 GREEN (the tight
  fresh read at zero world ticks after the sound batch — revision 4's
  fix). The L2 f2 leg REDESIGNED after two probe rounds: the long
  approach (e0 ≈ 5.4) stalls deterministically at ≈ 3.27 (OQ-3); the
  source-true canUse gate is ≥ 2.0 (not my arbitrary ≥ 4.0) — f2 now
  starts at e0 ≈ 3.3, converges (e1 = 2.397), and a NEW join-target
  discriminator (f2→head ≥ 3.5) proves f2 joined f1's tail rather than
  the head. L2 GREEN.
- **Revision 4 (post-stock-round-4)**: H3's fresh flags read moved to
  ZERO world ticks after the sound batch (the frozen-mode dump showed
  mount+jump+sound+0x22 in ONE packet batch — the old steps(3)-then-read
  order raced the deterministic +2-3-tick standing-flag clear and lost);
  the clear-phase messages now state the OBSERVED timing (+2-3 game
  ticks) instead of the refuted standCounter=20 expiry model, and the
  clear-timing mismatch is recorded as OQ-2 below. The L2 f2 leg gained
  a trajectory probe (per-10-tick e1 samples) to discriminate
  stalled-constant vs slow-convergence vs late-join.
- **Revision 3 (post-stock-round-2)**: H3/H4 position legs →
  churn-resistant shadow-position comparisons (the packet-class check
  flaked on a tracking restart re-syncing the same spot); the H3
  fresh-read failure dump filters chunk spam; the L2 f2 leg gained
  failure-path distance diagnostics; `position_reports` removed (dead);
  mutation m04 re-anchored to the new comparison.

- **Revision 1 (post-SmolMC-round-1)**: the `uuid_nbt_ints` helper emitted
  the all-semicolon typed-array form `[I;a;b;c;d]` — invalid SNBT on BOTH
  backends (SnbtGrammar.java:638 — comma-separated entries; the `;` marks
  only the `[I;` prefix; StringTagVisitor.java:71-85 prints the comma
  form). Fixed to `[I;a,b,c,d]` + the roundtrip unit test + 3 doc
  comments. The round-1 SmolMC `parsing.expected[]]` mask (L4) and the
  round-1 stock `argument.literal.incorrect[u|U]` (L4) had the SAME
  root cause. `edge_patrol` trap 12 had documented the convention
  empirically; this slice now cites it.
- **Revision 2 (post-stock-round-1)**: seven fixes, each root-caused in
  `unz/` (table in Run results): C1 registry-panic → raw jump scan;
  H6 premise refuted → console supplier read + natural wire bundle;
  L2 JSON-quoted CustomName → bare-content form ×3; L3/L4/L5 registry
  entries → fully qualified; H3 fresh-read failure message → persistent
  event-tail dump (root cause still open — see the H3 row).

## STATUS

**Gate-1 validated — INTEGRATED in `a9f70b4` (automated review, 2026-12-13; fresh non-author sessions; NOT independent human review).** Gate-1 (automated review, fresh non-author
session) returned ACCEPT_WITH_RESIDUALS (blocking set EMPTY); C-1..C-9
were applied in revision 7 and the re-audit of the corrected bytes
returned **GATE-1 VALIDATED** (RA-1..RA-6 all ACCEPT — automated
review). The re-audit's two non-blocking residuals (R-1 stale Mule
citations in chested.rs ×3; R-2 the STATUS bullet citing the pre-fix
confirmation run) were ruled FIX by the coordinator and applied in
revision 8 (C-10/C-11). The micro-round was coordinator-verified (spec-match to the validator's pre-specified
C-10/C-11; honest label: coordinator-verification, not an independent re-audit) and
**gate-2 passed EXACT**: compile rc=0 on the integrated tree, slice **1 passed /
14 failed / 14 ignored** rc=101 (the support unit test + 14 uniform
`commands.summon.failed` setup masks + 14 ignored stock witnesses), entities
namespace **162 / 652 / 530 == predicted exactly** (no inherited flip;
`zombie_and_skeleton` + `lifecycle mob_death` still ok). Gate-3 stock 14/14 green
(stock8 final bytes 255.01s + chested confirmation 3/3 61.67s). Gate-4 mutations
18/18 KILLED (round-1 INVALID from the corrupted cc-1.10.0 registry archived not
counted; needles verified against rustc's generated format; MUT restored
byte-identical). The full correction arc C-1..C-11 + the four gates are complete. All 29 registered tests
(14 dual scenarios × 2 backends + 1 support unit test):

- **Stock witnesses: 14/14 GREEN** (round 8 — the EXACT post-C-1..C-9
  staged bytes, exit 0, log `edge_tax_equine_stock8.log`, 255.01s.
  Round 7 is a REAL green run but on the revision-6 PRE-fix bytes, and
  round 6 on the comment-differing bytes was also 14/14 — attributed
  correctly in Run results). The C-10 micro-round touched chested.rs
  (3 Mule citations, one of them a failure-message string) → the
  chested-scenario confirmation re-run follows per the fix-round
  standard (log `edge_tax_equine_chested_confirm.log`).
- **SmolMC legs: 14/14 DESIGNED-RED SETUP MASKS** (uniform
  `commands.summon.failed` — round 3, log `edge_tax_equine_smol3.log`,
  exit 101; the classification is the production-surface finding, not a
  test defect). The support unit test
  `edge_tax_equine_uuid_nbt_roundtrip` is GREEN on both backends' builds
  (pure, no server).
- **Mutation round: 18/18 KILLED** (valid round, log
  `edge_tax_equine_mutations.log`, verdict table
  `edge_tax_equine_mut_table.txt`; round 1 was INVALID — three tooling
  defects, archived under `mutation_round1_buildfail/`, zero tests ran).
  Zero SURVIVED, zero INVALID in the valid round; MUT copy restored
  byte-identical (cmp-OK ×4).
- Two open questions recorded (OQ-2: the H3 standing-flag clear timing;
  OQ-3: the L2 long-approach caravan stall) — both are observed-vs-source
  divergences pinned by bounded invariants, never weakened assertions.

## U7 UNMASK STATUS (2026-12-20, base `5a7a3d0`, copy `ent-unmask-u7`)

**Supersedes the SmolMC-leg classification above for the 11 in-scope rows**
(horse H1-H6 + llama L1-L5; the chested C1-C3 + U1 rows are NOT in scope).
Staging: `.agent-state/agent/runs/unmask-u7-gates/`. All tests remain
**Awaiting validation** — no approval claimed.

### What changed

The old emergent mask (every equine/spit summon replying
`commands.summon.failed`) has **self-dissolved**: the roster is now 39 kinds,
horse/llama are LIVE (`MobKind::from_name` mobs.rs:194-195), and llama_spit is
reachable via the generic summon path (handlers.rs:1342-1345 → ui.rs:356-364 →
`sim_spawn_hurting`). The stale mask text was refreshed (support header
:305-335, horse :927-941, llama :195-224) to the current production facts.

### Per-row outcome (U2 ruling applied)

| Row | Outcome | Terminal state on SmolMC |
| --- | --- | --- |
| H1 temper-negative | SETUP-BLOCKED | RE-MASK `require_horse_taming_surface` |
| H2 temper-over-max | SETUP-BLOCKED | RE-MASK `require_horse_taming_surface` |
| H3 ridden-jump saddled | SETUP-BLOCKED | RE-MASK `require_horse_saddle_surface` |
| H4 ridden-jump unsaddled | SETUP-BLOCKED | RE-MASK `require_horse_flags_surface` |
| H5 eating (horse) | SETUP-BLOCKED | RE-MASK `require_eating_flags_surface` |
| H6 jump-strength | SETUP-BLOCKED | RE-MASK (stock-console guard, text refreshed) |
| L1 eating (llama) | SETUP-BLOCKED | RE-MASK `require_eating_flags_surface` |
| L2 caravan | SETUP-BLOCKED | RE-MASK (stock-console guard, text refreshed) |
| L3 angered-spit | **GENUINE DEFECT RED** | MISSING: no llama spit retaliation |
| L4 spit-owner-hit | **GENUINE DEFECT RED** | MISSING: player-owner resolution |
| L5 spit-ownerless | **GREEN PARITY** | passes |

The setup-blocked rows' first unmaterializable fixtures: **mount/leash**
(serverbound INTERACT 0x1a accepted-and-ignored, lib.rs:3481-3483 — no
SetPassengers/mobInteract/lead), **Temper/Tame/EatingHaystack/Bred summon NBT**
(dropped — vanilla AbstractHorse.readAdditionalSaveData :841-848 reads them),
**saddle equipment NBT** (`equipment_from_nbt` parses only `equipment.mainhand`,
handlers.rs:1114-1117), **index-18 flags wire** (`spawn_packets` emits only the
index-9 health metadata, mobs.rs:1028 → protocol-777/pvp.rs:577), and
**attribute-base / caravan data-get** (stock-console observables only). No
temper/tame roll, caravan-follow, or spit-retaliation simulation exists.

### The two genuine defect reds (fixture IS realizable; law violated)

- **L3 `angered_llama_spits_exactly_once`** — MISSING llama spit retaliation.
  The punch landed (the player_attack DamageEvent on the llama was observed —
  the `await_event` precondition passed), the FULL 150-tick retaliation window
  ran, and `llama_spit AddEntities = []`: SmolMC simulates no
  `LlamaHurtByTargetGoal`/`RangedAttackMob` and never spawns a llama_spit from
  an angered llama (Llama.java:349-366, 504-523). Repro:
  `vanilla_likeness::entities::edge_tax_equine_llama::angered_llama_spits_exactly_once`.
- **L4 `llama_spit_owner_hit_deals_one`** — MISSING player-owner resolution.
  `sim_spawn_hurting` (entities.rs:678-684) resolves the `Owner` UUID ONLY
  against `mobs.entities` (the inert blaze/zombie owners); a PLAYER lives in
  `members` and never appears there, so an owned spit summoned with a player
  Owner gets `owner = None` → the owner gate (`if !spit || owned`,
  entities.rs:3103) fails → NO DamageEvent. Vanilla `Projectile.getOwner()`
  (Projectile.java:92-94) resolves ANY entity UUID through the level. Wire
  evidence: the spit flies deterministically THROUGH the cow's bbox (t6 probe
  [4.0, 64.82, 0.53] inside the cow box) with zero DamageEvent and unchanged
  health. Repro:
  `vanilla_likeness::entities::edge_tax_equine_llama::llama_spit_owner_hit_deals_one`.

### Gate evidence

- **Stock-first 11/11 PASS** (threads=1, exact names, each `1 passed`, rc=0;
  logs `witnesses/stock-*.log`, summary `witnesses/stock-first-summary.log`).
- **Exploratory smolmc run** (base bytes, `witnesses/explor-*.log`): L5 GREEN;
  L3/L4 genuine defect reds; H1-H6/L1/L2 failed at their first unmaterializable
  precondition (re-masked above).
- gate-1 compile + rustfmt and the final smolmc shard on FINAL bytes: see
  `REPORT.txt` (expected shape pre-registered before the run).
- **No gate-4 mutation round** (task directive — these are pre-existing
  stock-backed law rows).
