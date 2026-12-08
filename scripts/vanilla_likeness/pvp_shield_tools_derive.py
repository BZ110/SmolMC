#!/usr/bin/env python3
"""Derive full-charge blocked melee damage and shield disable rows from vanilla 26.3."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[2]
j=root/'unz/net/minecraft/world/item'
materials={k:float(b) for k,b in re.findall(r'(\w+) = new ToolMaterial\(BlockTags\.\w+, \d+, [0-9.]+F, ([0-9.]+)F,',(j/'ToolMaterial.java').read_text())}
items=re.findall(r'public static final Item (\w+) = [^\n]*?\.(sword|axe|pickaxe|shovel|hoe)\(ToolMaterial\.(\w+), (-?[0-9.]+)F,',(j/'Items.java').read_text())
assert len(items)==35
props=(j/'Item.java').read_text(); assert re.search(r'Properties axe\([^\n]+\n\s+return this.tool\(material, BlockTags.MINEABLE_WITH_AXE, attackDamageBaseline, attackSpeedBaseline, 5.0F\)',props)
rows=[]
for item,kind,mat,base in items:
 raw=1+materials[mat]+float(base); item=item.lower()
 for hand,slot in [('main',36),('off',45)]:
  rows.append(f'    ({item}_{hand},"{item}",{slot},{raw:.1f},{str(kind=="axe").lower()}),\n')
(root/'crates/sessions/src/vanilla_likeness/combat/pvp_shield_tools_rows.rs').write_text('// Derived from Items.java, ToolMaterial.java, Item.Properties and BlocksAttacks.\nrows!{\n'+''.join(rows)+'}\n')
print(len(rows),'source-derived tool/hand rows')
