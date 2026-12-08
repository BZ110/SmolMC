#!/usr/bin/env python3
"""Generate stable single-block wax mappings from HoneycombItem + BlockItemIds."""
import re
from pathlib import Path
root=Path(__file__).resolve().parents[2]; j=root/'unz/net/minecraft'
text=(j/'world/item/HoneycombItem.java').read_text(); group=re.search(r'Stream.of\((.*?)\).forEach',text,re.S).group(1); names=re.findall(r'Blocks\.(\w+)',group);assert len(names)==15
ids=(j/'references/BlockItemIds.java').read_text();coll=(j/'world/level/block/WeatheringCopperCollection.java').read_text()
# Exclude multi-block/interactive/pose-dependent cases for dedicated fixtures.
excluded={'COPPER_DOOR','COPPER_CHEST','COPPER_TRAPDOOR','COPPER_GOLEM_STATUE'}
base={k:v for k,v in re.findall(r'WeatheringCopperCollection<BlockItemId> (\w+) = createSimpleCopper\("(\w+)"\)',ids)}
special=re.search(r'COPPER_BLOCK_SPECIAL_NAMES = new WeatheringCopperCollection.ByState<>\((.*?)\)',ids).group(1); special=re.findall(r'"([^"]+)"',special)
prefixes=re.search(r'PREFIXES = new WeatheringCopperCollection<>\((.*?)\);',coll).group(1); pref=re.findall(r'"([^"]*)"',prefixes); assert len(pref)==8
props={'CUT_COPPER_SLAB':'&[("type","top"),("waterlogged","false")]','CUT_COPPER_STAIRS':'&[("facing","west"),("half","top"),("shape","straight"),("waterlogged","false")]','COPPER_CHAIN':'&[("axis","x"),("waterlogged","false")]','LIGHTNING_ROD':'&[("facing","up"),("powered","false"),("waterlogged","false")]'}
rows=[]
for k in names:
 if k in excluded:continue
 b=special if k=='COPPER_BLOCK' else [base[k]]*4
 for i in range(4):
  src=pref[i]+b[i];dst=pref[4+i]+b[i];rows.append(f'    ({src},"{src}","{dst}",{props.get(k,"&[]")}),\n')
assert len(rows)==44
(root/'crates/sessions/src/vanilla_likeness/blocks/copper_wax_rows.rs').write_text('// Source: HoneycombItem.WAXABLES, BlockItemIds, WeatheringCopperCollection.PREFIXES.\nrows!{\n'+''.join(rows)+'}\n')
print(len(rows),'stable single-block mappings; excluded',sorted(excluded))
