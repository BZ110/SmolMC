#!/usr/bin/env python3
"""Generate supported identifier/shape/mining facts from original actual-runtime adapter output.
Private reference tag JSON is read only to derive supported numeric memberships;
no assets, JSON bodies or Mojang implementation are copied into deliverables.
"""
import argparse,json,re
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--candidates',type=Path,required=True);p.add_argument('--reference',type=Path,default=Path('unz'));a=p.parse_args()
extra=({4926,4927,4928,4929,4930,4962,30,6875,6882,5544,5550,5556,5562,6884,6886,6888,6890,24195,24197,3834}
       |{15177,15179,15249,15251,15273,15275}
       |set(range(89,98))
       |set(range(105,114))
       |set(range(5544,5567,2))
       |set(range(6867,6875))
       |set(range(7244,7308,2))
       |set(range(7308,7316,2))
       |set(range(8787,8851,4))
       |{8637,8638,8641,8642,8645,8646,8649,8650,8653,8654,8657,8658,8661,8662,8665,8666}
       |{10385,10387,10393,10395,10401,10403,10409,10411}
       |{2032,2033,2036,2037,2040,2041,2044,2045})
current=Path('crates/world/src/block_catalog.rs');supported=set(map(int,re.findall(r'StateInfo \{ id: (\d+)',current.read_text()))) | extra
rows=[r for r in json.loads(a.candidates.read_text())if r['id']in supported];assert len(rows)==len(supported)
def tag(name,seen=frozenset()):
 if name in seen:raise ValueError('cyclic reference tag')
 data=json.loads((a.reference/'data/minecraft/tags/block'/f'{name}.json').read_text());out=set()
 for v in data['values']:
  if isinstance(v,dict):v=v['id']
  if v.startswith('#'):out|=tag(v.removeprefix('#minecraft:'),seen|{name})
  else:out.add(v)
 return out
names=[
    'mineable/pickaxe','mineable/axe','mineable/shovel',
    'incorrect_for_iron_tool','sword_efficient','sword_instantly_mines',
    'incorrect_for_wooden_tool','incorrect_for_stone_tool','incorrect_for_diamond_tool',
    'climbable','fences','wooden_fences','fence_gates',
    'doors','wooden_doors','trapdoors','wooden_trapdoors',
    'beds','leaves','slabs','wooden_slabs','stairs','wooden_stairs',
    'fire','fall_damage_resetting','replaceable','crops','saplings',
]
tags={n:tag(n)for n in names};ids={r['name']:r['block_id']for r in rows}
Path('crates/sessions/data/mining_tags.json').write_text(json.dumps({'minecraft:'+n:sorted(ids[name]for name in tags[n]if name in ids)for n in names},indent=2)+'\n')
lines=['// Protocol-777 identifier/geometry/mining facts; actual runtime adapter and derived supported tags.','// No game assets or implementation bodies. Regenerate with scripts/generate_terrain_catalog.py.','#[rustfmt::skip]','pub static STATES: &[StateInfo] = &[']
for r in sorted(rows,key=lambda r:r['id']):
 props=','.join(k+'='+v for k,v in sorted(r['properties'].items()));boxes='&['+','.join('['+','.join(str(float(v))for v in b)+']'for b in r['boxes'])+']';n=r['name']
 hardness=repr(float(r['hardness']));item=r['item']
 fields=f"id: {r['id']}, name: {json.dumps(n)}, properties: {json.dumps(props)}, solid: {str(r['solid']).lower()}, opacity: {r['opacity']}, emission: {r['emission']}, item: {item}, default: {str(r['default']).lower()}, boxes: {boxes}, hardness: {hardness}, requires_tool: {str(r['requires_tool']).lower()}, replaceable: {str(r['replaceable']).lower()}, pickaxe: {str(n in tags['mineable/pickaxe']).lower()}, axe: {str(n in tags['mineable/axe']).lower()}, shovel: {str(n in tags['mineable/shovel']).lower()}, iron_correct: {str(n in tags['mineable/pickaxe']and n not in tags['incorrect_for_iron_tool']).lower()}, sword_speed: {340282350000000000000000000000000000000.0 if n in tags['sword_instantly_mines'] else 1.5 if n in tags['sword_efficient'] else 1.0}"
 lines.append('StateInfo { '+fields+' },')
lines.append('];');current.write_text('\n'.join(lines)+'\n');print('Generated',len(rows),'supported states and',len(tags),'bounded mining tags')
