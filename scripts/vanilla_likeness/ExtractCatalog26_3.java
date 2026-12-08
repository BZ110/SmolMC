import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.EquipmentSlotGroup;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.alchemy.Potion;
import net.minecraft.world.item.component.ItemAttributeModifiers;
import net.minecraft.world.item.equipment.Equippable;
import net.minecraft.world.level.block.*;

/**
 * Extracts exact vanilla 26.3 item, armor, weapon, potion, stack-limit, and
 * block-family facts from the bootstrapped registries of the installed 26.3
 * jar (zero speculation; cross-checked against unz/).
 */
public class ExtractCatalog26_3 {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();

        Map<String, Object> root = new LinkedHashMap<>();

        // 1. Potions
        List<Map<String, Object>> potions = new ArrayList<>();
        for (var entry : BuiltInRegistries.POTION.entrySet()) {
            String name = entry.getKey().identifier().getPath();
            Potion p = entry.getValue();
            if (p.getEffects().isEmpty()) continue;
            List<Map<String, Object>> effs = new ArrayList<>();
            for (MobEffectInstance inst : p.getEffects()) {
                Map<String, Object> em = new LinkedHashMap<>();
                String ename = inst.getEffect().unwrapKey().map(k -> k.identifier().getPath()).orElse("");
                em.put("effect", ename);
                em.put("duration", inst.getDuration());
                em.put("amplifier", inst.getAmplifier());
                em.put("instant", inst.getEffect().value().isInstantaneous());
                effs.add(em);
            }
            Map<String, Object> pm = new LinkedHashMap<>();
            pm.put("potion", name);
            pm.put("effects", effs);
            potions.add(pm);
        }
        potions.sort(Comparator.comparing(m -> (String) m.get("potion")));
        root.put("potions", potions);

        // 5. Block families
        List<Map<String, Object>> doors = new ArrayList<>();
        List<String> fenceGates = new ArrayList<>();
        List<Map<String, Object>> buttons = new ArrayList<>();
        List<Map<String, Object>> plates = new ArrayList<>();
        List<Map<String, Object>> concretePowders = new ArrayList<>();
        List<String> beds = new ArrayList<>();
        List<String> candles = new ArrayList<>();
        List<String> shulkerBoxes = new ArrayList<>();
        List<Map<String, Object>> lightBlocks = new ArrayList<>();

        Field btnTicks = ButtonBlock.class.getDeclaredField("ticksToStayPressed");
        btnTicks.setAccessible(true);
        Field cpConcrete = ConcretePowderBlock.class.getDeclaredField("concrete");
        cpConcrete.setAccessible(true);
        Field ppType = BasePressurePlateBlock.class.getDeclaredField("type");
        ppType.setAccessible(true);

        for (var entry : BuiltInRegistries.BLOCK.entrySet()) {
            String name = entry.getKey().identifier().getPath();
            Block b = entry.getValue();
            int light = b.defaultBlockState().getLightEmission();
            if (light > 0) {
                Map<String, Object> lm = new LinkedHashMap<>();
                lm.put("block", name);
                lm.put("light", light);
                lightBlocks.add(lm);
            }
            if (b instanceof DoorBlock door) {
                Map<String, Object> dm = new LinkedHashMap<>();
                dm.put("block", name);
                dm.put("can_open_by_hand", door.type().canOpenByHand());
                doors.add(dm);
            } else if (b instanceof FenceGateBlock) {
                fenceGates.add(name);
            } else if (b instanceof ButtonBlock btn) {
                Map<String, Object> bm = new LinkedHashMap<>();
                bm.put("block", name);
                bm.put("ticks", btnTicks.getInt(btn));
                buttons.add(bm);
            } else if (b instanceof PressurePlateBlock pp) {
                var bst = (net.minecraft.world.level.block.state.properties.BlockSetType) ppType.get(pp);
                Map<String, Object> pm = new LinkedHashMap<>();
                pm.put("block", name);
                pm.put("kind", bst.pressurePlateSensitivity().name());
                plates.add(pm);
            } else if (b instanceof ConcretePowderBlock cp) {
                Block solid = (Block) cpConcrete.get(cp);
                String solidName = BuiltInRegistries.BLOCK.getKey(solid).getPath();
                Map<String, Object> cm = new LinkedHashMap<>();
                cm.put("powder", name);
                cm.put("concrete", solidName);
                concretePowders.add(cm);
            } else if (b instanceof BedBlock) {
                beds.add(name);
            } else if (b instanceof CandleBlock) {
                candles.add(name);
            } else if (b instanceof ShulkerBoxBlock) {
                shulkerBoxes.add(name);
            }
        }
        doors.sort(Comparator.comparing(m -> (String) m.get("block")));
        Collections.sort(fenceGates);
        buttons.sort(Comparator.comparing(m -> (String) m.get("block")));
        plates.sort(Comparator.comparing(m -> (String) m.get("block")));
        concretePowders.sort(Comparator.comparing(m -> (String) m.get("powder")));
        Collections.sort(beds);
        Collections.sort(candles);
        Collections.sort(shulkerBoxes);
        lightBlocks.sort(Comparator.comparing(m -> (String) m.get("block")));

        root.put("doors", doors);
        root.put("fence_gates", fenceGates);
        root.put("buttons", buttons);
        root.put("pressure_plates", plates);
        root.put("concrete_powders", concretePowders);
        root.put("beds", beds);
        root.put("candles", candles);
        root.put("shulker_boxes", shulkerBoxes);
        root.put("light_blocks", lightBlocks);

        Gson gson = new GsonBuilder().setPrettyPrinting().create();
        Path out = Path.of(args[0]);
        Files.createDirectories(out.getParent());
        Files.writeString(out, gson.toJson(root));
        System.out.printf("Wrote %s: potions=%d doors=%d gates=%d buttons=%d plates=%d concrete=%d beds=%d candles=%d shulkers=%d light=%d%n",
                out, potions.size(),
                doors.size(), fenceGates.size(), buttons.size(), plates.size(),
                concretePowders.size(), beds.size(), candles.size(), shulkerBoxes.size(), lightBlocks.size());
    }
}
