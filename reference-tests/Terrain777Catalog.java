// Original metadata adapter; exports identifiers/numeric/collision facts, not assets or source.
import java.nio.file.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;

public final class Terrain777Catalog {
  public static void main(String[] args) throws Exception {
    SharedConstants.tryDetectVersion(); Bootstrap.bootStrap();
    var out = new ArrayList<Map<String,Object>>();
    for (var block : BuiltInRegistries.BLOCK) {
      String name=BuiltInRegistries.BLOCK.getKey(block).toString();
      for (var state : block.getStateDefinition().getPossibleStates()) {
        boolean managedContainer = (name.equals("minecraft:chest")
                && !state.getValue(net.minecraft.world.level.block.ChestBlock.WATERLOGGED))
            || (name.equals("minecraft:furnace")
                && !state.getValue(net.minecraft.world.level.block.AbstractFurnaceBlock.LIT));
        boolean supportedTorch =
            name.equals("minecraft:torch")
                || name.equals("minecraft:wall_torch")
                || (name.equals("minecraft:lantern")
                    && !state.getValue(net.minecraft.world.level.block.LanternBlock.WATERLOGGED))
                || (name.equals("minecraft:fire") && Block.getId(state) == 4962);
        boolean supportedFluid =
            (name.equals("minecraft:water") || name.equals("minecraft:lava"))
                && state.getFluidState().getAmount() >= 1;
        int stateId = Block.getId(state);
        boolean supportedWetSlab = stateId == 15177 || stateId == 15179
            || stateId == 15249 || stateId == 15251 || stateId == 15273 || stateId == 15275;
        boolean supportedCrop =
            name.equals("minecraft:farmland")
                || name.equals("minecraft:wheat")
                || (name.equals("minecraft:oak_sapling") && Block.getId(state) == 30);
        boolean supportedDoor = (name.equals("minecraft:oak_door")
                && !state.getValue(net.minecraft.world.level.block.DoorBlock.POWERED))
            || (name.equals("minecraft:oak_trapdoor")
                && !state.getValue(net.minecraft.world.level.block.TrapDoorBlock.POWERED)
                && !state.getValue(net.minecraft.world.level.block.TrapDoorBlock.WATERLOGGED))
            || (name.equals("minecraft:oak_fence")
                && !state.getValue(net.minecraft.world.level.block.FenceBlock.WATERLOGGED))
            || (name.equals("minecraft:oak_fence_gate")
                && !state.getValue(net.minecraft.world.level.block.FenceGateBlock.POWERED)
                && !state.getValue(net.minecraft.world.level.block.FenceGateBlock.IN_WALL))
            || (name.equals("minecraft:ladder")
                && !state.getValue(net.minecraft.world.level.block.LadderBlock.WATERLOGGED))
            || (name.equals("minecraft:white_bed")
                && !state.getValue(net.minecraft.world.level.block.BedBlock.OCCUPIED))
            || (name.equals("minecraft:tnt")
                && !state.getValue(net.minecraft.world.level.block.TntBlock.UNSTABLE));
        boolean bedEntity = name.equals("minecraft:white_bed");
        var shape=state.getCollisionShape(EmptyBlockGetter.INSTANCE,BlockPos.ZERO);
        boolean full=Block.isShapeFullBlock(shape);
        if (!shape.isEmpty() && !full && !managedContainer && !supportedTorch && !supportedDoor && !supportedCrop && !name.endsWith("_slab") && !name.endsWith("_stairs") && !name.equals("minecraft:snow")) continue;
        if ((!state.getFluidState().isEmpty() && !supportedFluid && !supportedWetSlab) || (state.hasBlockEntity() && !managedContainer && !bedEntity)) continue;
        if (state.getLightEmission()!=0 && !supportedTorch && !supportedFluid) continue;
        var row=new LinkedHashMap<String,Object>();
        row.put("replaceable",state.canBeReplaced());row.put("hardness",state.getDestroySpeed(EmptyBlockGetter.INSTANCE,BlockPos.ZERO));row.put("requires_tool",state.requiresCorrectToolForDrops());row.put("block_id",BuiltInRegistries.BLOCK.getId(block));row.put("id",Block.getId(state)); row.put("name",name);
        var props=new TreeMap<String,String>();
        state.getValues().forEach(v->{String s=v.toString();int at=s.indexOf('=');props.put(s.substring(0,at),s.substring(at+1));});
        row.put("properties",props);row.put("solid",full);row.put("opacity",state.getLightDampening());row.put("emission",state.getLightEmission());
        row.put("item",BuiltInRegistries.ITEM.getId(block.asItem()));row.put("default",state==block.defaultBlockState());
        row.put("friction",block.getFriction());
        row.put("boxes",shape.toAabbs().stream().map(b->new double[]{b.minX,b.minY,b.minZ,b.maxX,b.maxY,b.maxZ}).toList());out.add(row);
      }
    }
    Files.writeString(Path.of(args[0]),new com.google.gson.GsonBuilder().setPrettyPrinting().create().toJson(out));
    System.out.println("Exported bounded candidate metadata for "+out.size()+" states; block_states="+Block.BLOCK_STATE_REGISTRY.size()+" iron_pickaxe="+BuiltInRegistries.ITEM.getId(net.minecraft.world.item.Items.IRON_PICKAXE));
  }
}
