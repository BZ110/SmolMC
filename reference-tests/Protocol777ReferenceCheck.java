// Original interoperability harness. Uses an operator-owned official client JAR;
// no Mojang implementation, JAR or assets are included in this repository.
import io.netty.buffer.Unpooled;
import java.io.*;
import java.nio.file.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.protocol.game.GameProtocols;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.Items;

public final class Protocol777ReferenceCheck {
  static <T> net.minecraft.core.Registry<T> materialize(
      net.minecraft.resources.ResourceKey<? extends net.minecraft.core.Registry<T>> key,
      net.minecraft.core.HolderLookup.Provider provider) {
    var registry =
        new net.minecraft.core.MappedRegistry<T>(key, com.mojang.serialization.Lifecycle.stable());
    provider
        .lookupOrThrow(key)
        .listElements()
        .sorted(java.util.Comparator.comparing(h -> h.key().identifier().toString()))
        .forEach(
            h ->
                registry.register(
                    h.key(), h.value(), net.minecraft.core.RegistrationInfo.BUILT_IN));
    return registry.freeze();
  }

  public static void main(String[] args) throws Exception {
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    var lookup = net.minecraft.data.registries.VanillaRegistries.createWorldLookup();
    BuiltInRegistries.DATA_COMPONENT_INITIALIZERS
        .build(lookup)
        .forEach(net.minecraft.core.component.DataComponentInitializers.PendingComponents::apply);
    var base = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
    var dimensions = materialize(net.minecraft.core.registries.Registries.DIMENSION_TYPE, lookup);
    var damages = materialize(net.minecraft.core.registries.Registries.DAMAGE_TYPE, lookup);
    var clocks = materialize(net.minecraft.core.registries.Registries.WORLD_CLOCK, lookup);
    var extra =
        java.util.stream.Stream.of(
            new RegistryAccess.RegistryEntry<>(
                net.minecraft.core.registries.Registries.DIMENSION_TYPE, dimensions),
            new RegistryAccess.RegistryEntry<>(
                net.minecraft.core.registries.Registries.DAMAGE_TYPE, damages),
            new RegistryAccess.RegistryEntry<>(
                net.minecraft.core.registries.Registries.WORLD_CLOCK, clocks));
    var access =
        new RegistryAccess.ImmutableRegistryAccess(
            java.util.stream.Stream.concat(base.registries(), extra));
    var protocol =
        GameProtocols.CLIENTBOUND_TEMPLATE.bind(RegistryFriendlyByteBuf.decorator(access));
    var serverbound = GameProtocols.SERVERBOUND_TEMPLATE.bind(
        RegistryFriendlyByteBuf.decorator(access), new GameProtocols.Context() {
          public boolean hasInfiniteMaterials() { return false; }
          public boolean canUseCommandBlocks() { return false; }
        });
    var creativeServerbound = GameProtocols.SERVERBOUND_TEMPLATE.bind(
        RegistryFriendlyByteBuf.decorator(access), new GameProtocols.Context() {
          public boolean hasInfiniteMaterials() { return true; }
          public boolean canUseCommandBlocks() { return false; }
        });
    if (BuiltInRegistries.ATTRIBUTE.getId(
            net.minecraft.world.entity.ai.attributes.Attributes.ATTACK_SPEED.value())
        != 5) throw new AssertionError("attack-speed attribute ID mismatch");
    if (BuiltInRegistries.ITEM.getId(Items.IRON_SWORD) != 1045
        || BuiltInRegistries.ITEM.getId(Items.DIAMOND_SWORD) != 1050)
      throw new AssertionError("item registry identity mismatch");
    System.out.println("PASS actual 26.3 item IDs iron_sword=1045 diamond_sword=1050");
    if (BuiltInRegistries.PARTICLE_TYPE.getId(
                net.minecraft.core.particles.ParticleTypes.SWEEP_ATTACK)
            != 77
        || BuiltInRegistries.PARTICLE_TYPE.getId(
                net.minecraft.core.particles.ParticleTypes.DAMAGE_INDICATOR)
            != 14
        || BuiltInRegistries.PARTICLE_TYPE.getId(
                net.minecraft.core.particles.ParticleTypes.SMOKE)
            != 72) throw new AssertionError("particle registry mismatch");
    System.out.println("PASS actual particle IDs sweep_attack=77 damage_indicator=14 smoke=72");
    try (var in = new DataInputStream(Files.newInputStream(Path.of(args[0])))) {
      while (in.available() > 0) {
        String expected = in.readUTF();
        int n = in.readInt();
        byte[] body = in.readNBytes(n);

        var buffer = Unpooled.wrappedBuffer(body);
        if (expected.equals("ServerboundSetCreativeModeSlotPacket")) {
          var decoded = creativeServerbound.codec().decode(buffer);
          if (!(decoded instanceof net.minecraft.network.protocol.game.ServerboundSetCreativeModeSlotPacket slot)
              || slot.slotNum() != 44 || slot.itemStack().getItem() != Items.IRON_PICKAXE
              || slot.itemStack().getDamageValue() != 7 || buffer.isReadable()) {
            throw new AssertionError("creative slot or untrusted damage component mismatch");
          }
          var encoded = Unpooled.buffer();
          creativeServerbound.codec().encode(encoded, decoded);
          if (!java.util.Arrays.equals(body, io.netty.buffer.ByteBufUtil.getBytes(encoded)))
            throw new AssertionError("creative slot re-encode mismatch");
          System.out.println("PASS ServerboundSetCreativeModeSlotPacket exact vanilla decode/re-encode");
          continue;
        }
        if (expected.equals("ServerboundPlaceRecipePacket")) {
          var decoded = serverbound.codec().decode(buffer);
          if (!(decoded instanceof net.minecraft.network.protocol.game.ServerboundPlaceRecipePacket recipe)
              || recipe.containerId() != 5 || recipe.recipe().index() != 1
              || !recipe.useMaxItems() || buffer.isReadable()) {
            throw new AssertionError("place recipe window, recipe ID or flag mismatch");
          }
          var encoded = Unpooled.buffer();
          serverbound.codec().encode(encoded, decoded);
          if (!io.netty.buffer.ByteBufUtil.hexDump(encoded).equals("27050101"))
            throw new AssertionError("place recipe re-encode mismatch");
          System.out.println("PASS ServerboundPlaceRecipePacket exact vanilla decode/re-encode");
          continue;
        }
        if (expected.equals("ServerboundPlayerActionPacket")) {
          var input = new net.minecraft.network.FriendlyByteBuf(buffer);
          if (input.readVarInt() != 0x29) throw new AssertionError("player action packet ID");
          var decoded =
              net.minecraft.network.protocol.game.ServerboundPlayerActionPacket.STREAM_CODEC.decode(
                  input);
          if (decoded.getAction()
                  != net.minecraft.network.protocol.game.ServerboundPlayerActionPacket.Action
                      .SWAP_ITEM_WITH_OFFHAND
              || buffer.isReadable()) throw new AssertionError("off-hand enum/layout mismatch");
          System.out.println("PASS ServerboundPlayerActionPacket vanilla off-hand action 7");
          continue;
        }
        var decoded = protocol.codec().decode(buffer);
        if (!decoded.getClass().getSimpleName().equals(expected))
          throw new AssertionError(expected + " decoded as " + decoded.getClass().getSimpleName());
        if (buffer.isReadable())
          throw new AssertionError(expected + " trailing bytes " + buffer.readableBytes());
        if (decoded
            instanceof
            net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket inventory) {
          if (inventory.containerId() == 0) {
            if (inventory.items().size() != 46
                || inventory.items().get(36).getItem() != Items.IRON_SWORD
                || inventory.items().get(9).getItem() != Items.DIAMOND_SWORD
                || inventory.items().get(36).getCount() != 1)
              throw new AssertionError("inventory item/slot mismatch");
          } else if (inventory.containerId() == 5) {
            if (inventory.items().size() != 46 || inventory.stateId() != 1
                || inventory.items().getFirst().getItem() != Items.OAK_PLANKS
                || inventory.items().getFirst().getCount() != 4
                || inventory.items().get(1).getItem() != Items.OAK_LOG) {
              throw new AssertionError("crafting input or output mismatch");
            }
          } else if (inventory.containerId() == 6) {
            if (inventory.items().size() != 39 || inventory.stateId() != 10
                || inventory.items().get(0).getItem() != Items.RAW_IRON
                || inventory.items().get(0).getCount() != 2
                || inventory.items().get(1).getItem() != Items.CHARCOAL
                || inventory.items().get(2).getItem() != Items.IRON_INGOT)
              throw new AssertionError("furnace slot layout mismatch");
          } else if (inventory.containerId() != 4 || inventory.stateId() != 9
              || inventory.items().size() != 63
              || inventory.items().getFirst().getItem() != Items.IRON_PICKAXE
              || inventory.items().getFirst().getDamageValue() != 7
              || inventory.carriedItem().getItem() != Items.DIAMOND_SWORD) {
            throw new AssertionError("chest contents mismatch");
          }
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundOpenScreenPacket menu) {
          var expectedType = switch (menu.getContainerId()) {
            case 4 -> net.minecraft.world.inventory.MenuType.GENERIC_9x3;
            case 5 -> net.minecraft.world.inventory.MenuType.CRAFTING;
            case 6 -> net.minecraft.world.inventory.MenuType.FURNACE;
            case 9 -> net.minecraft.world.inventory.MenuType.GENERIC_9x6;
            default -> throw new AssertionError("Unexpected screen ID");
          };
          String title = switch (menu.getContainerId()) {
            case 4 -> "Chest";
            case 5 -> "Crafting";
            case 9 -> "Large Chest";
            default -> "Furnace";
          };
          if (menu.getType() != expectedType || !menu.getTitle().getString().equals(title)) {
            throw new AssertionError("window type or title mismatch");
          }
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundContainerSetDataPacket data
            && (data.getContainerId() != 6 || data.getId() != 2 || data.getValue() != 30))
          throw new AssertionError("furnace progress property mismatch");
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundLevelEventPacket hit
            && ((hit.getType() != 2019 && hit.getType() != 2020) || hit.getData() != 2
                || !hit.getPos().equals(new net.minecraft.core.BlockPos(8, 64, 11))
                || hit.isGlobalEvent()))
          throw new AssertionError("mining level event mismatch");
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket block) {
          var bs = block.getBlockState();
          boolean ok =
              (bs.is(net.minecraft.world.level.block.Blocks.FURNACE)
                      && bs.getValue(net.minecraft.world.level.block.state.properties.BlockStateProperties.LIT))
                  || bs.is(net.minecraft.world.level.block.Blocks.TORCH)
                  || (bs.is(net.minecraft.world.level.block.Blocks.WALL_TORCH)
                      && bs.getValue(net.minecraft.world.level.block.WallTorchBlock.FACING)
                          == net.minecraft.core.Direction.NORTH)
                  || bs.is(net.minecraft.world.level.block.Blocks.OAK_DOOR)
                  || bs.is(net.minecraft.world.level.block.Blocks.LANTERN)
                  || bs.is(net.minecraft.world.level.block.Blocks.OAK_TRAPDOOR)
                  || (bs.getBlock() instanceof net.minecraft.world.level.block.BedBlock);
          if (!ok) throw new AssertionError("block update state mismatch: " + bs);
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundRecipeBookAddPacket book) {
          if (!book.replace() || book.entries().size() != 11)
            throw new AssertionError("recipe book entry count or replace flag mismatch");
          var oak = book.entries().getFirst().contents();
          if (oak.id().index() != 0 || oak.craftingRequirements().orElseThrow().size() != 1
              || !(oak.display() instanceof net.minecraft.world.item.crafting.display.ShapelessCraftingRecipeDisplay display)
              || !(display.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay result)
              || !result.stack().item().is(Items.OAK_PLANKS.builtInRegistryHolder())
              || result.stack().count() != 4)
            throw new AssertionError("oak plank recipe display mismatch");
          var furnaceRecipe = book.entries().get(2).contents();
          if (furnaceRecipe.id().index() != 2
              || !(furnaceRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay shaped)
              || shaped.width() != 3 || shaped.height() != 3 || shaped.ingredients().size() != 9
              || !(shaped.ingredients().get(4) instanceof net.minecraft.world.item.crafting.display.SlotDisplay.Empty)
              || !(shaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay out)
              || !out.stack().item().is(Items.FURNACE.builtInRegistryHolder())
              || out.stack().count() != 1)
            throw new AssertionError("furnace recipe display mismatch");
          var torchRecipe = book.entries().get(3).contents();
          if (torchRecipe.id().index() != 3
              || !(torchRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay torchShaped)
              || torchShaped.width() != 1 || torchShaped.height() != 2 || torchShaped.ingredients().size() != 2
              || !(torchShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay torchOut)
              || !torchOut.stack().item().is(Items.TORCH.builtInRegistryHolder())
              || torchOut.stack().count() != 4)
            throw new AssertionError("torch recipe display mismatch");
          var chestRecipe = book.entries().get(4).contents();
          if (chestRecipe.id().index() != 4
              || !(chestRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay chestShaped)
              || chestShaped.width() != 3 || chestShaped.height() != 3
              || !(chestShaped.ingredients().get(4) instanceof net.minecraft.world.item.crafting.display.SlotDisplay.Empty)
              || !(chestShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay chestOut)
              || !chestOut.stack().item().is(Items.CHEST.builtInRegistryHolder())
              || chestOut.stack().count() != 1)
            throw new AssertionError("chest recipe display mismatch");
          var axeRecipe = book.entries().get(5).contents();
          if (axeRecipe.id().index() != 5
              || !(axeRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay axeShaped)
              || axeShaped.width() != 2 || axeShaped.height() != 3 || axeShaped.ingredients().size() != 6
              || !(axeShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay axeOut)
              || !axeOut.stack().item().is(Items.IRON_AXE.builtInRegistryHolder())
              || axeOut.stack().count() != 1)
            throw new AssertionError("iron axe recipe display mismatch");
          var doorRecipe = book.entries().get(8).contents();
          if (doorRecipe.id().index() != 8
              || !(doorRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay doorShaped)
              || doorShaped.width() != 2 || doorShaped.height() != 3 || doorShaped.ingredients().size() != 6
              || !(doorShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay doorOut)
              || !doorOut.stack().item().is(Items.OAK_DOOR.builtInRegistryHolder())
              || doorOut.stack().count() != 3)
            throw new AssertionError("oak door recipe display mismatch");
          var diaPickRecipe = book.entries().get(9).contents();
          if (diaPickRecipe.id().index() != 9
              || !(diaPickRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay dpShaped)
              || !(dpShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay dpOut)
              || !dpOut.stack().item().is(Items.DIAMOND_PICKAXE.builtInRegistryHolder()))
            throw new AssertionError("diamond pickaxe recipe display mismatch");
          var chestplateRecipe = book.entries().get(10).contents();
          if (chestplateRecipe.id().index() != 10
              || !(chestplateRecipe.display() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay cpShaped)
              || !(cpShaped.result() instanceof net.minecraft.world.item.crafting.display.SlotDisplay.ItemStackSlotDisplay cpOut)
              || !cpOut.stack().item().is(Items.IRON_CHESTPLATE.builtInRegistryHolder()))
            throw new AssertionError("iron chestplate recipe display mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundLightUpdatePacket light) {
          var data = light.lightData();
          if (data.blockYMask().cardinality() != data.blockUpdates().size()
              || data.skyYMask().cardinality() != data.skyUpdates().size()
              || (data.blockYMask().isEmpty() && data.emptyBlockYMask().isEmpty()))
            throw new AssertionError("light packet mask/array mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundPlaceGhostRecipePacket ghost) {
          if (ghost.containerId() != 5
              || !(ghost.recipeDisplay() instanceof net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay display)
              || display.width() != 3 || display.height() != 3 || display.ingredients().size() != 9)
            throw new AssertionError("ghost recipe layout mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundUpdateRecipesPacket recipes) {
          var set = recipes.itemSets().get(net.minecraft.world.item.crafting.RecipePropertySet.FURNACE_INPUT);
          if (set == null
              || !set.test(new net.minecraft.world.item.ItemStack(Items.COBBLESTONE))
              || !set.test(new net.minecraft.world.item.ItemStack(Items.RAW_IRON))
              || !set.test(new net.minecraft.world.item.ItemStack(Items.OAK_LOG))
              || set.test(new net.minecraft.world.item.ItemStack(Items.DIRT))
              || !recipes.stonecutterRecipes().entries().isEmpty())
            throw new AssertionError("furnace input property set mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundContainerClosePacket menu
            && menu.getContainerId() != 4) {
          throw new AssertionError("chest window close mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundBlockEventPacket lid
            && (lid.getBlock() != net.minecraft.world.level.block.Blocks.CHEST
                || !lid.getPos().equals(new net.minecraft.core.BlockPos(10, 64, 8))
                || lid.getB0() != 1 || lid.getB1() < 0 || lid.getB1() > 1)) {
          throw new AssertionError("chest lid block event mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSoundPacket sound
            && sound.getSource() == net.minecraft.sounds.SoundSource.BLOCKS) {
          boolean chestSound = sound.getVolume() == 0.5f && sound.getX() == 10.5 && sound.getY() == 64.5;
          boolean doorSound = sound.getVolume() == 1.0f && sound.getX() == 13.5 && sound.getY() == 64.5;
          if (!chestSound && !doorSound) {
            throw new AssertionError("block sound position or volume mismatch: " + sound.getVolume() + " @" + sound.getX() + "," + sound.getY());
          }
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSoundPacket sound
            && sound.getSound().value().location().toString().equals("minecraft:entity.creeper.primed")
            && (sound.getSource() != net.minecraft.sounds.SoundSource.HOSTILE
                || sound.getVolume() != 1.0f || sound.getPitch() != 0.5f)) {
          throw new AssertionError("creeper fuse sound mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSetEquipmentPacket equipment
            && equipment.getEntity() == 118
            && (equipment.getSlots().getFirst().getFirst() != net.minecraft.world.entity.EquipmentSlot.MAINHAND
                || !equipment.getSlots().getFirst().getSecond().is(net.minecraft.world.item.Items.BOW))) {
          throw new AssertionError("skeleton bow equipment mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSetEntityDataPacket entityData
            && entityData.id() == 118) {
          var member = net.minecraft.world.entity.Mob.class.getDeclaredField("DATA_MOB_FLAGS_ID");
          member.setAccessible(true);
          var accessor = (net.minecraft.network.syncher.EntityDataAccessor<?>) member.get(null);
          var data = entityData.packedItems().getFirst();
          if (data.id() != accessor.id() || data.serializer() != accessor.serializer()
              || !Byte.valueOf((byte) 4).equals(data.value())) {
            throw new AssertionError("mob aggression metadata mismatch");
          }
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundCooldownPacket cd) {
          if (!cd.cooldownGroup().toString().equals("minecraft:shield") || cd.duration() != 100)
            throw new AssertionError("cooldown packet mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundExplodePacket ex) {
          if (ex.radius() != 4.0f || ex.blockCount() != 3 || !ex.playSound())
            throw new AssertionError("explode packet mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSetHealthPacket hp) {
          if (hp.getHealth() != 14.0f || hp.getFood() != 12 || hp.getSaturation() != 3.5f)
            throw new AssertionError("health packet mismatch");
        }
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundSetEntityMotionPacket motion) {
          var expectedMotion = new net.minecraft.world.phys.Vec3(.4,.4,-.4);
          if (motion.movement().subtract(expectedMotion).lengthSqr() > 3e-9)
            throw new AssertionError("velocity semantic decode mismatch: " + motion.movement());
        }
        var encoded = Unpooled.buffer();
        protocol.codec().encode(encoded, decoded);
        byte[] back = new byte[encoded.readableBytes()];
        encoded.readBytes(back);
        if (decoded instanceof net.minecraft.network.protocol.game.ClientboundUpdateRecipesPacket) {
          if (back.length != body.length)
            throw new AssertionError(expected + " reference re-encode length mismatch");
          var redecoded = (net.minecraft.network.protocol.game.ClientboundUpdateRecipesPacket)
              protocol.codec().decode(Unpooled.wrappedBuffer(back));
          var reset = redecoded.itemSets().get(net.minecraft.world.item.crafting.RecipePropertySet.FURNACE_INPUT);
          if (reset == null
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.COBBLESTONE))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.SAND))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.RED_SAND))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.OAK_LOG))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.RAW_IRON))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.RAW_COPPER))
              || !reset.test(new net.minecraft.world.item.ItemStack(Items.RAW_GOLD))
              || reset.test(new net.minecraft.world.item.ItemStack(Items.DIRT))
              || !redecoded.stonecutterRecipes().entries().isEmpty())
            throw new AssertionError("furnace input round-trip set mismatch");
        } else if (!java.util.Arrays.equals(body, back)) {
          throw new AssertionError(expected + " reference re-encode mismatch");
        }
        System.out.println("PASS " + expected + " exact vanilla decode/re-encode");
      }
    }
  }
}
