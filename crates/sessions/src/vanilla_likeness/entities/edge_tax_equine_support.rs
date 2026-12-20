//! `edge_tax_equine` support — the TYPE-AXIS EQUINE family (horse temper /
//! jump / chest / eating-flag; donkey+mule chest+jump; llama caravan /
//! spit / eating-flag). Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/`. This module holds
//! ONLY helpers + constants + the wire-shape inventory; every scenario lives
//! in `edge_tax_equine_horse.rs` / `edge_tax_equine_chested.rs` /
//! `edge_tax_equine_llama.rs` with its own VANILLA/PATH/EXPECT/WHY/DETECTS/
//! LIMITS block.
//!
//! # Reuse (established cross-slice pattern — `edge_tame2_support` chains
//! `edge_breed_support` → `edge_drops_support`, `edge_ride_support`)
//!
//! - `dual!` (one SmolMC test + one `#[ignore]`d stock witness per
//!   scenario), `op_player`, `cmd`, `poke`, `steps`, `await_event`,
//!   `await_event_bulk`, `bulk_steps`, `sounds_named`, `added`,
//!   `removed_at`, `inventory`, `clear`, `slot`, `meta_bool/byte/int/float`,
//!   `summon_wait_frac`, `summon_wait_trim`, `frac_coord`, `pen3`,
//!   `horse_flags`, `assert_tamed_bit`, `paired_meta`, `assert_one_eat_sound`,
//!   `assert_one_angry_sound(_baby)`, `feed`, `await_passengers`, `rig`,
//!   `set_passengers_events` — all via `super::edge_tame2_support::*`.
//! - `data_pos3` / `data_pos3_opt` (stock-only console `data get entity`
//!   position readers) via `super::edge_proj3_support`.
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! assigns ids through the class tree; the chain is VERIFIED against the
//! committed `edge_tame2`/`edge_spawn_nbt` layouts)
//!
//! - Entity 0-7, LivingEntity 8-14 (health = 9), Mob 15, AgeableMob 16-17
//!   (baby 16, age-locked 17) — `edge_spawn_nbt`/`edge_tame2` established.
//! - `AbstractHorse.DATA_ID_FLAGS` = **18** (AbstractHorse.java:122); bits:
//!   FLAG_TAME 0x02 (123), FLAG_BRED 0x08 (124), FLAG_EATING 0x10 (125),
//!   FLAG_STANDING 0x20 (126), FLAG_OPEN_MOUTH 0x40 (127). tame2 asserted
//!   0x02/0x20; THIS slice adds the 0x10 eating leg (H5/L1).
//! - Subclass accessors (each subclass calls `super.defineSynchedData` first):
//!   - `Horse.DATA_ID_TYPE_VARIANT` = **19** (Horse.java:44) — raw int,
//!     packed `variant.getId() & 255 | markings.getId() << 8`
//!     (`setVariantAndMarkings` Horse.java:92-94). Raw pass-through on the
//!     wire is PINNED by `edge_spawn_nbt::int_variant_tags` (Variant:1030 /
//!     99999 unvalidated) — CITED, not re-pinned.
//!   - `AbstractChestedHorse.DATA_ID_CHEST` = **19**
//!     (AbstractChestedHorse.java:37) — BOOLEAN, the chested family
//!     (donkey/mule/llama). NOTE the index-19 dual meaning: a plain horse's
//!     index 19 is its packed variant; a chested horse's is the chest flag.
//!   - `Llama.DATA_STRENGTH_ID` = **20** / `Llama.DATA_VARIANT_ID` = **21**
//!     (Llama.java:74-75) — the tame2/`edge_spawn_nbt` llama layout (CLAMP
//!     variant on read, raw strength clamped by `setStrength` 90-92).
//!
//! # Temper (the 26.3 contract — the scout ledger's "0-10 temper /
//! charge-attack" row is REFUTED by this build's source)
//!
//! - `temper` is a PLAIN int field (AbstractHorse.java:140) — NO wire
//!   surface (tame2 trap 2). `getTemper` 271-273, `setTemper` 275-277,
//!   `modifyTemper` 279-284 clamps to `[0, getMaxTemper()]`.
//! - `getMaxTemper()` = **100** (AbstractHorse.java:414-416); the Llama
//!   override is 30 (Llama.java:306-308 — tame2 covered).
//! - There is NO `increaseTemper`/`decreaseTemper` pair and NO charge/buck
//!   attack anywhere in the equine package (grep-verified: the temper
//!   consumers are `RunAroundLikeCrazyGoal`, `AbstractHorse.handleEating`
//!   gate 506, and NBT 835/845 ONLY). The temper economy of THIS build is
//!   exactly the mount-roll contract below.
//! - NBT read: `setTemper(input.getIntOr("Temper", 0))`
//!   (AbstractHorse.java:845) — **NO clamp on load**; write:
//!   `output.putInt("Temper", ...)` (835).
//! - The ONLY behavioral consumer: `RunAroundLikeCrazyGoal.tick`
//!   (RunAroundLikeCrazyGoal.java:53-79): gate `!isTamed &&
//!   nextInt(adjustedTickDelay(50)) == 0` (54); Player passenger →
//!   `maxTemper > 0 && nextInt(maxTemper) < temper` → `tameWithName` +
//!   RETURN (66-68); else `modifyTemper(5)` (71) → `ejectPassengers` +
//!   `makeMad` + broadcast EntityEvent 6 (74-76). Roll cadence:
//!   `adjustedTickDelay(50)` = `reducedTickDelay(50)` = 25 (Goal.java
//!   48-50); `Mob.serverAiStep` full-selects every 2 id-ticks → one roll
//!   CHECK per two server ticks → 1/50 per tick → P(no roll in n ticks) =
//!   (24/25)^(n/2) (the tame2 ramp arithmetic, reused verbatim).
//! - Consequence (the H1/H2 rows): the roll outcome is a step function of
//!   temper — `temper >= 100` → EVERY roll succeeds (`nextInt(100)` ∈
//!   [0,99] < 100 ≤ temper); `temper <= 0` → NO roll can succeed
//!   (`nextInt(100) < temper <= 0` unsatisfiable); `0 < temper < 100` →
//!   probabilistic (tame2's ramp pinned that band). NBT loads bypass the
//!   clamp, so `{Temper:-5}` and `{Temper:150}` reach the roll raw.
//!
//! # Jump (the 26.3 contract — sound + rearing flag; NO impulse)
//!
//! - Packet path: `ServerboundPlayerCommandPacket.Action` ordinals
//!   (ServerboundPlayerCommandPacket.java:61): STOP_SLEEPING 0,
//!   START_SPRINTING 1, STOP_SPRINTING 2, **START_RIDING_JUMP 3**,
//!   STOP_RIDING_JUMP 4, OPEN_INVENTORY 5, START_FALL_FLYING 6. Harness
//!   builder `out::player_command(entity, action, data)`
//!   (harness/packets.rs:2107-2114). `handlePlayerInput`
//!   (ServerGamePacketListenerImpl.java:435-443) only stores input + shift
//!   — the PlayerInput jump bit does NOT trigger a riding jump.
//! - `handlePlayerCommand` START_RIDING_JUMP
//!   (ServerGamePacketListenerImpl.java:2000-2008):
//!   `entity = player.getControlledVehicle()`; if `instanceof
//!   PlayerRideableJumping`: `vehicle.canJump() && data > 0` →
//!   `vehicle.handleStartJump(data)`. `getControlledVehicle`
//!   (Entity.java:4029-4031) = the vehicle ONLY when its
//!   `getControllingPassenger()` is this player.
//! - `AbstractHorse.getControllingPassenger` (1005-1017): ONLY when
//!   `isSaddled()` AND the first passenger is a Player; else the Entity
//!   default `null` (Entity.java:3878-3880). `canJump()` = `isSaddled()`
//!   (AbstractHorse.java:932-934).
//! - `isSaddled()` = `hasItemInSlot(SADDLE) && isEquippableInSlot(item,
//!   SADDLE)` (Mob.java:925-935); `isEquippableInSlot`
//!   (LivingEntity.java:4245-4249) = the item's Equippable component exists,
//!   its slot matches, `canUseSlot(slot)` AND
//!   `canBeEquippedBy(typeHolder)`. `AbstractHorse.canUseSlot(SADDLE)`
//!   BASE gate (:255-257) = `isAlive && !isBaby && isTamed` — but that
//!   base is NOT a hard precondition of every jump row: Horse overrides
//!   `canUseSlot` → unconditional `true` (Horse.java:237-240), and so
//!   does SkeletonHorse (SkeletonHorse.java:181-183) — for those the
//!   item-slot + tag gates carry; the base tame gate binds donkey/mule
//!   (no override — grep-verified). Llamas are tag-blocked regardless
//!   (below). The fixtures keep `{Tame:1b}` as a recorded extra, not a
//!   load-bearing gate for the horse rows.
//!   `Equippable.canBeEquippedBy` (Equippable.java:113-115) = allowedEntities
//!   empty OR contains the type; the saddle's allowedEntities is the
//!   `minecraft:can_equip_saddle` tag
//!   (`data/minecraft/tags/entity_type/can_equip_saddle.json`: horse,
//!   skeleton_horse, zombie_horse, donkey, mule, pig, strider, camel,
//!   camel_husk, nautilus, zombie_nautilus — **NO llama**). Consequence:
//!   a llama can NEVER be "saddled" (even with the item in the slot via
//!   NBT) → `canJump` false → the jump packet is a no-op — the C1 llama leg
//!   pins exactly that gate.
//! - `handleStartJump(jumpScale)` (AbstractHorse.java:937-941):
//!   `allowStandSliding = true` (plain field) + `standIfPossible()` +
//!   `playJumpSound()`. `standIfPossible` (731-736):
//!   `canPerformRearing() && (isEffectiveAi() || !isClientSide())` →
//!   `setStanding(20)` — server-side ALWAYS passes the second clause;
//!   `canPerformRearing()` is true for the horse family (base 359-361) and
//!   FALSE for the Llama (Llama.java:256-258). `setStanding(20)`
//!   (716-720): setEating(false) + FLAG_STANDING 0x20 + `standCounter = 20`;
//!   `tick` (615-617) decrements and clears at 0 → the flag lives ~20 ticks
//!   (the tame2 makeMad-guard window).
//! - `playJumpSound` (826-828): `SoundEvents.HORSE_JUMP`, volume **0.4F**,
//!   pitch **1.0F** (exact literals). Overrides: Donkey → `DONKEY_JUMP`
//!   (Donkey.java:52-55), Mule → `MULE_JUMP` (Mule.java:45-48), same shape.
//!   The Llama has NO override → it would inherit HORSE_JUMP, but that path
//!   is UNREACHABLE for llamas (the can_equip_saddle gate above) — recorded
//!   as a dead inheritance, not asserted.
//! - **NO impulse in this build**: the vertical kick would be
//!   `executeRidersJump` (811-824, `impulse = getJumpPower(amount)`), driven
//!   from `tickRidden` (769-775) ONLY while `playerJumpPendingScale > 0` —
//!   and that field is written ONLY by `onPlayerJump` (918-929), which has
//!   NO CALLER anywhere in `unz/` (grep-verified: the
//!   `PlayerRideableJumping` interface declaration + the AbstractHorse /
//!   AbstractNautilus implementations + the `Camel.java:292` super-call are
//!   the only matches). `getPlayerJumpPendingScale`
//!   (PlayerRideableJumping.java:17-19: `>= 90 → 1.0` else
//!   `0.4 + 0.4·amt/90`) is therefore dead code too. The H3 no-position-
//!   packet assertion pins this absence (a live impulse would send
//!   `dy ≈ 0.7·4096 ≈ 2867` in 1/4096 move units).
//! - Jump-strength ATTRIBUTE (the H6 row): `getJumpPower(multiplier)`
//!   (LivingEntity.java:2509-2511) = JUMP_STRENGTH·multiplier·
//!   getBlockJumpFactor() + jumpBoost. JUMP_STRENGTH is SYNCABLE
//!   (Attributes.java:30 `setSyncable(true)`); tracking-start sends ALL
//!   syncable attributes (ServerEntity.java:345-351 →
//!   `ClientboundUpdateAttributesPacket`). Bases: horse 0.7
//!   (`createBaseHorseAttributes` AbstractHorse.java:405-407); chested family
//!   0.5 + MOVEMENT_SPEED 0.175 (`createBaseChestedHorseAttributes`
//!   AbstractChestedHorse.java:61-63). Natural finalize randomizes
//!   `generateJumpStrength` = 0.4 + 0.2·(d1+d2+d3), di ∈ [0,1) → **[0.4,
//!   1.0)** (AbstractHorse.java:984-986 via Horse.randomizeAttributes
//!   53-64); an NBT summon skips finalizeSpawn (tame2 trap 5) and keeps the
//!   base.
//!
//! # Eating flag (the H5/L1 rows)
//!
//! - FLAG_EATING 0x10 of index 18 (AbstractHorse.java:125; `isEating`
//!   238-240, `setEating` 712-714). NBT: `EatingHaystack` boolean —
//!   write 833, read `setEating(getBooleanOr("EatingHaystack", false))` 843.
//! - `aiStep` (560-590): the grass-eating block is gated by
//!   `canEatGrass()` (574; base true 603-605, **Llama override FALSE**
//!   Llama.java:433-435): SET path `!isEating && !isVehicle &&
//!   nextInt(300) == 0 && below is GRASS_BLOCK` → setEating(true)
//!   (575-577, RNG); CLEAR path `isEating && ++eatingCounter > 50` → reset +
//!   setEating(false) (579-582, deterministic). `eatingCounter` (134) starts
//!   0 → an NBT-loaded eating state clears on its **51st aiStep**.
//!   `aiStep` is NOT NoAI-gated (only `serverAiStep`/goals are — the tame2
//!   burnUndead precedent), so a NoAI fixture still runs the counter.
//!   `doPlayerRide` (520) also clears eating — the fixtures stay unmounted.
//!
//! # Chest (the C2/C3 rows)
//!
//! - Chest flag = index 19 BOOLEAN (AbstractChestedHorse.java:37, 56-59);
//!   NBT `ChestedHorse` boolean (write 91, read 109) + the `Items` list with
//!   per-slot validation (92-102, 111-121).
//! - Equip path `AbstractChestedHorse.mobInteract` (161-187): food FIRST
//!   (168-170), then `!isTamed → makeMad` (172-175), then
//!   `!hasChest && itemStack.is(Items.CHEST)` → `equipChest` (177-180):
//!   `setChest(true)` + `playChestEquipsSound()` + `itemStack.consume(1,
//!   player)` + `createInventory()` (189-194). The equip sound is
//!   species-specific: base `DONKEY_CHEST` volume 1.0 pitch (0.8,1.2)
//!   (201-203), Mule override `MULE_CHEST` (Mule.java:50-53), Llama override
//!   `LLAMA_CHEST` (Llama.java:291-293) — same (1.0, (0.8,1.2)) shape.
//! - Inventory size: `getInventoryColumns` = 5 chested base
//!   (AbstractChestedHorse.java:206-208) / **Llama strength**
//!   (Llama.java:296-298); `getInventorySize(columns) = columns · 3`
//!   (AbstractMountInventoryMenu.java:91-93) → llama chest = strength·3
//!   slots (3-15). Menu-open observable ONLY (secondary-use inventory —
//!   the harness interact always writes `usingSecondaryAction = false`,
//!   tame2 trap 10) — recorded, NOT asserted.
//! - Death drop: `dropEquipment` (79-86): `hasChest →
//!   spawnAtLocation(Blocks.CHEST)` + `setChest(false)`; called from
//!   `dropAllDeathLoot` (LivingEntity.java:1649-1660) OUTSIDE the
//!   `shouldDropLoot` gate (`!isBaby && MOB_DROPS`, 592-594) — so the chest
//!   block drops even when the loot-table leg is gated. The donkey loot
//!   TABLE (leather 0-2 — `edge_loot2_rows.rs` entities/donkey row, data
//!   catalog) may co-emit leather ItemEntities; the C3 row filters by item
//!   name.
//!
//! # Caravan (the L2 row)
//!
//! - `LlamaFollowCaravanGoal` (registered Llama.java:122, speed
//!   2.0999999046325684):
//!   - `canUse` (26-80): `!isLeashed && !inCaravan` → gather LLAMA /
//!     TRADER_LLAMA within the self bbox inflated (9, 4, 9) (28-30); pass 1
//!     prefers candidates `inCaravan() && !hasCaravanTail()` (42-49); pass 2
//!     (only if pass 1 found none) prefers `isLeashed() &&
//!     !hasCaravanTail()` (54-65); no candidate → false (67-69);
//!     `closestDistSquare < 4.0` → false (69-71 — followers must start ≥ 2
//!     blocks out); `!closest.isLeashed() && !firstIsLeashed(closest, 1)` →
//!     false (71-73 — the chain must bottom out at a LEASHED llama within
//!     depth 8); else `joinCaravan(closest)` → true (74-75).
//!   - `canContinueToUse` (83-107): `inCaravan && head.isAlive &&
//!     firstIsLeashed(this, 0)`; `distSqr > 676` (26 blocks) → speed-up
//!     branch (`speedModifier ≤ 3.0` → ×1.2 + `distCheckCounter =
//!     reducedTickDelay(40)` = 20 → keep; past 3.0 with counter 0 → stop);
//!     else decrement the counter → true.
//!   - `stop` (110-113): `leaveCaravan()` + speed reset 2.1. `tick`
//!     (116-127): when in a caravan and the leash holder is NOT a
//!     `LeashFenceKnotEntity`, `moveTo(head + normalize(head−me)·max(dist−2,
//!     0), speed)` — the follower converges to ~2 blocks of its head.
//!   - `firstIsLeashed` (129-144): `counter > 8 → false`; in caravan → head
//!     leashed ? true : recurse into the head; not in caravan → false.
//!     (`CARAVAN_LIMIT = 8` is declared at 16 but the recursion hardcodes 8.)
//! - Caravan state (`joinCaravan`/`leaveCaravan`/`inCaravan`/
//!   `getCaravanHead`/`hasCaravanTail`, Llama.java:389-412) is PLAIN fields
//!   — NO wire surface; the ONLY observable is the followers' POSITION
//!   convergence (the goal's MOVE leg) — read stock-side via console
//!   `data get entity` (the `edge_proj3_support::data_pos3` pattern).
//! - Leash attach (the fixture path): `Entity.interact` (2537-2552): held
//!   item is LEAD + the mob's current leash holder is NOT a Player +
//!   `canHaveALeashAttachedTo(player)` (Leashable.java:57-59: centre
//!   distance ≤ `leashSnapDistance()` = 12.0, Leashable.java:197-199, AND
//!   `canBeLeashed` — Mob.java:1402-1404 `!(instanceof Enemy)`, true for
//!   llamas) + `isAlive` → `setLeashedTo(player, true)` + **LEAD_TIED sound
//!   `item.lead.tied`** (SoundEvents.java:927; volume 1.0 pitch 1.0 defaults)
//!   + `itemStack.shrink(1)` + SUCCESS_SERVER. The sound + the consumed lead
//!   are the within-scenario positive evidence that the leash happened.
//!   NOTE: the sneak-interact branch (Entity.java:2467-2503) is the
//!   re-gather path for mobs ALREADY leashed to the player — the fixtures
//!   interact WITHOUT sneaking.
//!
//! # Llama spit (the L3/L4/L5 rows)
//!
//! - Attack chain: player punch → `HurtByTargetGoal.canUse`
//!   (timestamp change + `canAttack`; UNIVERSAL_ANGER gamerule default
//!   FALSE — GameRules.java:82) → `Llama.LlamaHurtByTargetGoal` (Llama.java
//!   504-523) sets the target; `RangedAttackGoal(this, 1.25, 40, 20.0)`
//!   (Llama.java:123; interval 40, radius 20 → radiusSqr 400) fires
//!   `performRangedAttack` → `spit` after the ~41-tick countdown (the
//!   edge_proj3 J25 witness verified the cadence against stock).
//! - `spit` (Llama.java:349-366): spawns `LlamaSpit(level, this)` aimed
//!   `(xd, yd + yo, zd)` with `yo = sqrt(xd²+zd²)·0.2`, speed 1.5,
//!   uncertainty `rangedAttackUncertainty` = **10.0** (443-445) +
//!   `entity.llama.spit` sound 1.0/(0.8,1.2) + `didSpit = true`.
//! - **Single-spit unwind**: `LlamaHurtByTargetGoal.canContinueToUse`
//!   (510-522): `didSpit → setDidSpit(false) + return false` → the goal
//!   stops → `TargetGoal.stop` (TargetGoal.java:88-91) `setTarget(null)` →
//!   `RangedAttackGoal` loses its target (and at point-blank range its
//!   navigation is already stopped — distSqr ≤ 400 + seeTime ≥ 5 →
//!   `navigation.stop`, RangedAttackGoal.java:84-86 — so `canContinueToUse`
//!   fails). Net contract: ONE spit per provocation. edge_proj3 J25 pinned
//!   the FIRST spit's flight law (drag 0.99 / gravity 0.06) and explicitly
//!   did NOT pin the count over a long window — L3 does.
//! - `LlamaSpit` (projectile/LlamaSpit.java): gravity 0.06 (35-37), airDrag
//!   0.99 (65-67); `tick` (40-62): move with the OLD movement, discard when
//!   the bbox touches no air (51-54) or in water (55-57), else drag+gravity;
//!   `onHitEntity` (70-86): damage **1.0F** via `damageSources().spit(this,
//!   livingOwner)` ONLY when `getOwner() instanceof LivingEntity` — an
//!   OWNERLESS spit deals NO damage (the gate fails) and is not discarded on
//!   entity hit (it passes through; only block/water/no-air terminal);
//!   `onHitBlock` (89-95) discards. `Projectile.canHitEntity`
//!   (Projectile.java:368-374): `canBeHitByProjectile && (owner == null ||
//!   leftOwner || !owner.isPassengerOfSameVehicle(entity))`.
//! - Owner NBT: `Projectile.readAdditionalSaveData` reads `Owner` via
//!   `EntityReference.read` (Projectile.java:52, 117-122) =
//!   `UUIDUtil.CODEC` = a fixed-size-4 INT array
//!   (`[I;mostHigh,mostLow,leastHigh,leastLow]` — UUIDUtil.java:24-25,
//!   64-66: `new UUID(int[0]<<32 | int[1]&0xFFFFFFFF, ...)`). The client's
//!   own UUID (`Client::uuid`, harness/mod.rs:1273) converts via
//!   [`uuid_nbt_ints`].
//! - Spawn-position offset (the `LlamaSpit(level, owner)` ctor, 28-32) is
//!   yaw-dependent (server-side `yBodyRot`) — NOT asserted; the L4/L5 rows
//!   summon the spit DIRECTLY with explicit `Pos` + `Motion` NBT instead
//!   (Entity.java:2328 reads `Motion` via Vec3.CODEC, default ZERO), which
//!   makes the flight deterministic (drag/gravity only, no aim RNG).
//! - The `minecraft:spit` DAMAGE TYPE is covered by the combat area
//!   (`edge_audit_exhaustion` spit row via `/damage`; `generated_damage_types`
//!   id 1292 region) — CITED. The `LlamaSpit.onHitEntity` 1.0F code path +
//!   the owner gate are NOT covered anywhere (edge_proj3 J25 explicitly
//!   left the hit branch unasserted as RNG) — L4/L5 pin them deterministically.
//!
//! # SmolMC surface (the U7 mask class — evidence-based, re-verified 2026-12-20)
//!
//! U7 UNMASK WAVE (base 5a7a3d0): the old emergent mask — every equine/spit
//! summon replying `commands.summon.failed` — has SELF-DISSOLVED. The roster
//! is now 39 kinds and horse/llama are LIVE (`MobKind::from_name`
//! replication/mobs.rs:194-195), and llama_spit is reachable through the
//! generic summon path (commands/handlers.rs:1342-1345 → replication/ui.rs:356-364
//! → `sim_spawn_hurting`). The `cmd` helper's `commands.summon.success`
//! assertion now PASSES for horse/llama/llama_spit. What REMAINS absent are
//! the PER-ROW fixture surfaces — the U7 SETUP masks (the [`require_*_surface`]
//! helpers below, the U4 witch precedent):
//!
//! - Summon NBT parse surface ABSENT: Temper/Tame/EatingHaystack/Bred are
//!   NOT parsed (vanilla reads them at AbstractHorse.readAdditionalSaveData
//!   :841-848), and `equipment_from_nbt` parses ONLY `equipment.mainhand`
//!   (handlers.rs:1114-1117) — no saddle slot.
//! - Index-18 flags wire ABSENT: `spawn_packets` emits ONLY the index-9
//!   health metadata for horse/llama (mobs.rs:1028 → `pvp::metadata` writes
//!   index 9, protocol-777/pvp.rs:577) — no AbstractHorse.DATA_ID_FLAGS byte.
//! - Mount/leash ABSENT: serverbound INTERACT (0x1a) is accepted-and-ignored
//!   (lib.rs:3481-3483) — no mount/SetPassengers/mobInteract/lead.
//! - Attribute base / caravan data-get are STOCK-CONSOLE observables only.
//! - No temper/tame roll, no caravan-follow, no llama spit-retaliation sim.
//!
//! The per-row outcome classification (U7): H1-H6 + L1/L2 are SETUP-BLOCKED
//! (re-masked); L3/L4 are genuine DEFECT reds (the fixture IS realizable and
//! the law is violated); L5 is GREEN parity. The stock witnesses carry the
//! whole contract.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_proj3_support::data_pos3;
pub(super) use super::edge_tame2_support::*;

/// `AbstractHorse.DATA_ID_FLAGS` (AbstractHorse.java:122) — the shared
/// horse-family flags byte.
pub(super) const IDX_FLAGS: u8 = 18;
/// `AbstractChestedHorse.DATA_ID_CHEST` (AbstractChestedHorse.java:37) —
/// the chested family's chest flag (donkey/mule/llama).
pub(super) const IDX_CHEST: u8 = 19;
/// FLAG_EATING (AbstractHorse.java:125) — bit 0x10 of index 18.
pub(super) const FLAG_EATING: i8 = 0x10;
/// FLAG_STANDING (AbstractHorse.java:126) — bit 0x20 of index 18 (same
/// value as `edge_tame2_support::HORSE_FLAG_STANDING`; re-declared here so
/// the jump rows read locally).
pub(super) const FLAG_STANDING: i8 = 0x20;
/// `ServerboundPlayerCommandPacket.Action.START_RIDING_JUMP` ordinal
/// (ServerboundPlayerCommandPacket.java:61).
pub(super) const START_RIDING_JUMP: i32 = 3;

/// The player UUID as the `Owner` NBT int array vanilla reads back
/// (`[I;mostHigh,mostLow,leastHigh,leastLow]` — comma-separated elements, SnbtGrammar.java:638 / StringTagVisitor.java:71-85).
///
/// VANILLA: `UUIDUtil.CODEC` (UUIDUtil.java:24-25) = `Codec.INT_STREAM`
/// fixed at size 4; `uuidFromIntArray` (64-66) rebuilds
/// `new UUID((long) a[0] << 32 | (long) a[1] & 0xFFFFFFFF, (long) a[2] << 32
/// | (long) a[3] & 0xFFFFFFFF)`. `Projectile.readAdditionalSaveData`
/// (Projectile.java:117-122) reads `Owner` through it.
/// WHY: big-endian 128-bit split into two 64-bit halves, each split into
/// two 32-bit words — the same layout `EntityReference` writes.
pub(super) fn uuid_nbt_ints(uuid: &[u8; 16]) -> String {
    let most = i64::from_be_bytes([
        uuid[0], uuid[1], uuid[2], uuid[3], uuid[4], uuid[5], uuid[6], uuid[7],
    ]);
    let least = i64::from_be_bytes([
        uuid[8], uuid[9], uuid[10], uuid[11], uuid[12], uuid[13], uuid[14], uuid[15],
    ]);
    format!(
        "[I;{},{},{},{}]",
        (most >> 32) as i32,
        (most & 0xFFFF_FFFF) as i32,
        (least >> 32) as i32,
        (least & 0xFFFF_FFFF) as i32
    )
}

/// Round-trip self-check for [`uuid_nbt_ints`] against
/// `UUIDUtil.uuidFromIntArray` semantics (a wrong byte order would still
/// parse as SOME UUID — the check pins the exact layout, including the
/// Java `(int) (long)` narrowing of the two low words, which wrap as i32).
#[test]
fn edge_tax_equine_uuid_nbt_roundtrip() {
    let u: [u8; 16] = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE,
        0xFF,
    ];
    // most = 0x0011223344556677 → words 0x00112233 / 0x44556677;
    // least = 0x8899AABBCCDDEEFF → words 0x8899AABB / 0xCCDDEEFF, the two
    // low patterns exceeding i32::MAX and narrowing (wrapping) like Java.
    assert_eq!(
        uuid_nbt_ints(&u),
        format!(
            "[I;{},{},{},{}]",
            0x0011_2233i32, 0x4455_6677i32, 0x8899_AABBu32 as i32, 0xCCDD_EEFFu32 as i32
        )
    );
    // And the decode side: the four words must rebuild the SAME UUID.
    let s = uuid_nbt_ints(&u);
    let words: Vec<i32> = s
        .trim_start_matches("[I;")
        .trim_end_matches(']')
        .split(',')
        .map(|w| w.parse().unwrap())
        .collect();
    assert_eq!(words.len(), 4);
    let most = ((words[0] as i64) << 32) | (words[1] as i64 & 0xFFFF_FFFF);
    let least = ((words[2] as i64) << 32) | (words[3] as i64 & 0xFFFF_FFFF);
    let rebuilt = [
        (most >> 56) as u8,
        (most >> 48) as u8,
        (most >> 40) as u8,
        (most >> 32) as u8,
        (most >> 24) as u8,
        (most >> 16) as u8,
        (most >> 8) as u8,
        most as u8,
        (least >> 56) as u8,
        (least >> 48) as u8,
        (least >> 40) as u8,
        (least >> 32) as u8,
        (least >> 24) as u8,
        (least >> 16) as u8,
        (least >> 8) as u8,
        least as u8,
    ];
    assert_eq!(rebuilt, u);
}

/// All `SetEntityData` reports of ONE index for one entity, in arrival
/// order: (tick, value). The initial tracking snapshot and every later
/// change-dirty report appear here (`ServerEntity` sends the tracked-data
/// snapshot with the AddEntity, then `sendChanges` on each dirty index).
pub(super) fn meta_reports(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(k, _)| *k == index)
                .map(|(_, v)| (e.tick, v.clone())),
            _ => None,
        })
        .collect()
}

/// All position-sounds of one registry name with their wire shape:
/// (tick, volume, pitch). Matches both the registry-id and the inline-string
/// encodings via the same filter as `sounds_named`, but keeps the shape.
pub(super) fn sound_reports(ev: &[Event], name: &str) -> Vec<(u64, f32, f32)> {
    let want = crate::vanilla_likeness::vanilla::sound(name);
    let full = format!("minecraft:{name}");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                volume,
                pitch,
                ..
            }
            | Cb::SoundEntity {
                sound,
                inline,
                volume,
                pitch,
                ..
            } if *sound == want || inline.as_deref() == Some(full.as_str()) => {
                Some((e.tick, *volume, *pitch))
            }
            _ => None,
        })
        .collect()
}

/// Asserts exactly one sound of `name` in `ev` with the EXACT volume/pitch
/// shape (the jump-sound literals: `playJumpSound` 0.4/1.0,
/// AbstractHorse.java:826-828; the `playSound` default for LEAD_TIED is
/// 1.0/1.0).
pub(super) fn assert_one_sound_exact(ev: &[Event], name: &str, volume: f32, pitch: f32, ctx: &str) {
    let found = sound_reports(ev, name);
    assert_eq!(
        found.len(),
        1,
        "vanilla: exactly one `{name}` for {ctx}, got {found:?}:\n{}",
        crate::vanilla_likeness::harness::fmt_events(ev)
    );
    let (_, v, p) = found[0];
    assert!(
        (v - volume).abs() < 1e-6 && (p - pitch).abs() < 1e-6,
        "vanilla: `{name}` for {ctx} carries volume {volume}/pitch {pitch} \
         (the call-site literals), got {v}/{p}"
    );
}

/// Asserts exactly one sound of `name` in `ev` with the exact volume and a
/// pitch STRICTLY inside (lo, hi) — the randomized-pitch shapes
/// (`1.0 + (rand-rand)*0.2` → (0.8, 1.2) open interval: `getVoicePitch`
/// LivingEntity.java:2457-2459 style; the chest-equip sounds use
/// `(rand-rand)*0.2 + 1.0` — AbstractChestedHorse.java:201-203).
pub(super) fn assert_one_sound_volume_range(
    ev: &[Event],
    name: &str,
    volume: f32,
    lo: f32,
    hi: f32,
    ctx: &str,
) {
    let found = sound_reports(ev, name);
    assert_eq!(
        found.len(),
        1,
        "vanilla: exactly one `{name}` for {ctx}, got {found:?}:\n{}",
        crate::vanilla_likeness::harness::fmt_events(ev)
    );
    let (_, v, p) = found[0];
    assert!(
        (v - volume).abs() < 1e-6,
        "vanilla: `{name}` for {ctx} carries volume {volume}, got {v}"
    );
    assert!(
        p > lo && p < hi,
        "vanilla: `{name}` for {ctx} pitch strictly inside ({lo}, {hi}), got {p}"
    );
}

/// A fresh metadata read of the flags byte (index 18) of an entity the
/// CLIENT still tracks — `None` means the default 0 was never synced
/// (`SynchedEntityData.set` dirties only on change). Delegates to the
/// tame2-proven `horse_flags` reader.
pub(super) fn flags_of(c: &Client, id: i32) -> Option<i8> {
    horse_flags(c, id)
}

// ---------------------------------------------------------------------------
// U7 (2026-12-20) PRECISE per-row SETUP masks — the U4
// `require_pillager_surface` / `require_fire_fixture_surface` precedent
// (`edge_tax_monsters_witch_support.rs:457-500`). Each helper is a NO-OP on
// stock and panics with the SETUP MASK text on SmolMC, so the setup-blocked
// equine rows never execute their (unmaterializable) contract on SmolMC —
// MASK territory (the stock witnesses carry the contract), NOT defect-red
// territory. The 39-kind roster makes horse/llama/llama_spit SUMMONABLE (the
// old `commands.summon.failed` emergent mask self-dissolved); what REMAINS
// absent are the per-row fixture surfaces cited in each mask.
// ---------------------------------------------------------------------------

/// The SETUP mask of the horse taming-roll rows (H1/H2): the mount-and-roll
/// fixture requires the ABSENT mount surface AND the Temper NBT, and no
/// temper/tame roll simulation exists. No-op on stock.
pub(super) fn require_horse_taming_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, taming-fixture-dependent): edge_tax \
             horse {what} — the mount-and-roll fixture requires surfaces SmolMC does \
             not have: serverbound INTERACT (0x1a) is accepted-and-ignored \
             (lib.rs:3481-3483 `link.act`), so NO mount/SetPassengers/mobInteract; \
             the {{Temper:...}} summon NBT is DROPPED (no Temper parse — vanilla \
             AbstractHorse.java:845 `getIntOr(\"Temper\", 0)` reads it); and no \
             temper/tame roll simulation exists. The vanilla contract asserted below \
             is stock-witnessed only."
        );
    }
}

/// The SETUP mask of the horse ridden-jump SADDLED row (H3): the saddle
/// equipment fixture requires the ABSENT equipment-NBT surface. No-op on stock.
pub(super) fn require_horse_saddle_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, saddle-fixture-dependent): edge_tax \
             horse {what} — the saddle fixture requires the absent equipment-NBT \
             surface: `equipment_from_nbt` parses ONLY `equipment.mainhand` \
             (handlers.rs:1114-1117), so the {{equipment:{{saddle:...}}}} key is \
             DROPPED and no SADDLE slot syncs (ServerEntity.java:353+ → \
             ClientboundSetEquipmentPacket slot 7); the {{Tame:...}} NBT is DROPPED \
             too (AbstractHorse.java:846); and the mount (INTERACT 0x1a, \
             lib.rs:3481) is absent. The vanilla contract asserted below is \
             stock-witnessed only."
        );
    }
}

/// The SETUP mask of the horse ridden-jump UNSADDLED row (H4): the law reads
/// the index-18 flags byte, which SmolMC never syncs. No-op on stock.
pub(super) fn require_horse_flags_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, flags-fixture-dependent): edge_tax \
             horse {what} — the law reads the index-18 flags byte, which SmolMC \
             never syncs for horse/llama (`spawn_packets` emits ONLY the index-9 \
             health metadata, mobs.rs:1028 → protocol-777/pvp.rs:577 — no \
             AbstractHorse.DATA_ID_FLAGS index 18); the {{Tame:...}} NBT is DROPPED \
             (AbstractHorse.java:846); and the mount (INTERACT 0x1a, lib.rs:3481) is \
             absent. The vanilla contract asserted below is stock-witnessed only."
        );
    }
}

/// The SETUP mask of the eating-flag rows (H5 horse / L1 llama): the eating
/// premise requires the ABSENT EatingHaystack NBT AND index-18 wire surface.
/// No-op on stock.
pub(super) fn require_eating_flags_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, eating-fixture-dependent): edge_tax \
             {what} — the eating premise requires two absent surfaces: the \
             {{EatingHaystack:...}} summon NBT is DROPPED (no EatingHaystack parse — \
             vanilla AbstractHorse.java:843 `getBooleanOr(\"EatingHaystack\", false)` \
             reads it), and the index-18 flags byte it loads is never synced for \
             horse/llama (`spawn_packets` emits ONLY index-9 health, mobs.rs:1028). \
             The vanilla contract asserted below is stock-witnessed only."
        );
    }
}
