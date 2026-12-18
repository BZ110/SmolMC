# Area Validation: `entities::edge_persist2_*` (G8: M65/M93/M99)

- **Status:** Validated across Gates 1–4; ready for integration commit.
- **Scope:** Persistence across server restart (`Stock::restart` / `WorldSave` restart) for `PersistenceRequired` & `requiresCustomPersistence()` (passenger/leash + >128 block despawn proof), non-mob entities (`item_frame`, `glow_item_frame`, `painting`, `armor_stand`, `oak_boat`, `oak_chest_boat`, `minecart`, `chest_minecart`, `furnace_minecart`, `block_display`, `text_display`, `item_display`, `interaction`, `cushion`, `area_effect_cloud`), and both `LeashData.CODEC` branches (`BlockPos` `.noSave()` knot recreate + entity-to-entity `UUID` restore on tick 1 + late joiner pairing).

## Gate Results

1. **Gate-1 (`vl-validator` automated non-author review — NOT independent human review):**
   - Rounds 1 & 2 caught real bugs (`set_simulation_distance` RPC gate, `text_opacity` signed SNBT byte, `AreaEffectCloud` `tick(15)` 2.70 math, `HARNESS DEADLOCK GUARD`, and `ServerLevel.java:387` + `ServerChunkCache.java:335` unconditional frozen `chunkMap.tick()` flush).
   - **Round-3 Verdict:** **`ACCEPT_WITH_RESIDUALS`** (blocking set **EMPTY**; minor residual: short vs `world/entity/` docblock prefix style on tests 2–4).
2. **Gate-2 (Live SmolMC):**
   - `vanilla_likeness::entities::edge_persist2_`: **0 passed**, **1 failed** (`armor_stand_persists_across_smolmc_restart` SETUP missing `/summon armor_stand`, `rc=101`, `0` decode errors), **5 ignored** (`_stock`).
3. **Gate-3 (Live unmodified Stock 26.3 witnesses):**
   - `edge_persist2_stock::`: **5/5 PASS** (`0` failed).
4. **Gate-4 (Throwaway mutation in `${VL_WORK_DIR:-/tmp/vl-work}/mut-persist2`, deleted after verification):**
   - Mutated Cushion `DYE_COLOR` expected value `Some(14)` -> `Some(13)` in `persist_displays_interaction_cushion_and_area_effect_cloud`: target failed specifically (`rc=101`, `Some(14) != Some(13)`); companion `persist_decorations_item_frame_glow_frame_painting_and_armor_stand` passed (`1 passed; 0 failed`).

## Vanilla Source Citations (`unz/net/minecraft/`)

- `world/entity/Mob.java:419,448,749-781` — `PersistenceRequired` save/load + `requiresCustomPersistence()`.
- `world/entity/decoration/ItemFrame.java:134,181,193,350-390`, `BlockAttachedEntity.java:48-55`, `Painting.java:145-158,216-218`, `ArmorStand.java:56,74-84,160-185`, `network/protocol/game/ClientboundSetEquipmentPacket.java:49-53`.
- `world/entity/vehicle/boat/AbstractBoat.java:772-779`, `AbstractChestBoat.java:57-66,89-93`, `world/entity/vehicle/minecart/AbstractMinecart.java:54-60,481-501`, `MinecartChest.java:53-55,68-83`, `MinecartFurnace.java:27,48,55-63,136-151`, `server/level/ServerLevel.java:387,413-431`, `server/level/ServerChunkCache.java:323-336`.
- `world/entity/Display.java:48-62,191-247,520-906`, `Interaction.java:25-70`, `decoration/Cushion.java:43-58,208-281`, `AreaEffectCloud.java:33-45,215-237,353-388`.
- `world/entity/Leashable.java:74-116,153-168,403-436`, `EntityTypes.java:252` (`.noSave()` `LEASH_KNOT`), `server/level/ServerEntity.java:381-386`.
