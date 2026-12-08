// Original metadata adapter; exports identifiers/numeric/collision facts, not assets or source.
// Exports every protocol-777 block state; the Rust generator interns the facts.
import java.nio.file.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.phys.shapes.Shapes;

public final class Terrain777Catalog {
  public static void main(String[] args) throws Exception {
    SharedConstants.tryDetectVersion(); Bootstrap.bootStrap();
    var out = new ArrayList<Map<String,Object>>();
    for (var block : BuiltInRegistries.BLOCK) {
      String name=BuiltInRegistries.BLOCK.getKey(block).toString();
      for (var state : block.getStateDefinition().getPossibleStates()) {
        var shape=Shapes.empty();
        try { shape=state.getCollisionShape(EmptyBlockGetter.INSTANCE,BlockPos.ZERO); }
        catch (RuntimeException e) { System.err.println("collision fallback "+name+": "+e); }
        boolean full=Block.isShapeFullBlock(shape);
        var row=new LinkedHashMap<String,Object>();
        row.put("replaceable",state.canBeReplaced());row.put("hardness",state.getDestroySpeed(EmptyBlockGetter.INSTANCE,BlockPos.ZERO));row.put("requires_tool",state.requiresCorrectToolForDrops());row.put("block_id",BuiltInRegistries.BLOCK.getId(block));row.put("id",Block.getId(state)); row.put("name",name);
        var props=new TreeMap<String,String>();
        state.getValues().forEach(v->{String s=v.toString();int at=s.indexOf('=');props.put(s.substring(0,at),s.substring(at+1));});
        row.put("properties",props);row.put("solid",full);row.put("opacity",state.getLightDampening());row.put("emission",state.getLightEmission());
        row.put("item",BuiltInRegistries.ITEM.getId(block.asItem()));row.put("default",state==block.defaultBlockState());
        row.put("friction",block.getFriction());row.put("block_entity",state.hasBlockEntity());
        row.put("boxes",shape.toAabbs().stream().map(b->new double[]{b.minX,b.minY,b.minZ,b.maxX,b.maxY,b.maxZ}).toList());out.add(row);
      }
    }
    // Property value order per block (the state-id strides), for exact parsing.
    var defs=new LinkedHashMap<String,Object>();
    for (var block : BuiltInRegistries.BLOCK) {
      var ps=new ArrayList<Object>();
      for (var p : block.getStateDefinition().getProperties()) {
        ps.add(List.of(p.getName(), values(p)));
      }
      defs.put(BuiltInRegistries.BLOCK.getKey(block).toString(), ps);
    }
    var all=new LinkedHashMap<String,Object>();all.put("states",out);all.put("properties",defs);
    Files.writeString(Path.of(args[0]),new com.google.gson.Gson().toJson(all));
    System.out.println("Exported metadata for "+out.size()+" states; block_states="+Block.BLOCK_STATE_REGISTRY.size()+" blocks="+BuiltInRegistries.BLOCK.size());
  }
  static <T extends Comparable<T>> List<String> values(net.minecraft.world.level.block.state.properties.Property<T> p) {
    var vs=new ArrayList<String>();for (T v : p.getPossibleValues()) vs.add(p.getName(v));return vs;
  }
}
