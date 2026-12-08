#!/usr/bin/env python3
"""Generate the full protocol-777 item registry facts and deterministic loot facts, no game assets.
Reads operator-owned reference JSON (the Items777Catalog export, which includes Tool
components, equippable flags and BlockItem blocks); rejects loot structures outside
this subset. Run after scripts/generate_terrain_catalog.py (block defaults, tool sets).

Layout (all static, O(1) by item id, no per-lookup allocation): ITEM_PROFILE interns
the numeric facts, ITEM_STATE holds the BlockItem default state, ITEM_NAME_* is an
interned name pool with an FNV-1a open-addressing index, TOOLS holds Tool rules over
the world crate's TOOL_SETS membership bits.
"""
import json,re,argparse
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--items',type=Path,required=True);p.add_argument('--reference',type=Path,default=Path('unz'));a=p.parse_args()
data=json.loads(a.items.read_text());items={r['name']:r for r in data['items']}
states=Path('crates/world/src/block_catalog.rs').read_text()
blocks={m[0]:int(m[1])for m in re.findall(r'BlockRow \{ name: "([^"]+)", first: \d+, default: (\d+),',states)}
tool_sets=json.loads(re.search(r'pub static TOOL_SETS: \[&str; \d+\] = (\[.*?\]);',states)[1])
names=set(blocks) - {'minecraft:chest','minecraft:furnace'}
loot={};sources={}
def condition(c):
 if c is None:return True
 if c=='minecraft:tool/can_silk_touch':return False
 if isinstance(c,dict)and c.get('type')=='minecraft:survives_explosion':return True
 raise ValueError('unsupported condition')
def entry(e):
 if not condition(e.get('condition')):return None
 if e.get('functions'):raise ValueError('functions')
 if e['type']=='minecraft:item':return e['name']
 if e['type']=='minecraft:alternatives':
  for c in e['children']:
   v=entry(c)
   if v:return v
  return None
 raise ValueError('unsupported entry')
for name in sorted(names):
 f=a.reference/'data/minecraft/loot_table/blocks'/f'{name.split(":")[1]}.json'
 if not f.exists():continue
 try:
  d=json.loads(f.read_text());pools=d.get('pools',[])
  if len(pools)!=1:continue
  pool=pools[0]
  if pool.get('rolls')!=1 or pool.get('functions') or len(pool['entries'])!=1 or not condition(pool.get('condition')):continue
  target=entry(pool['entries'][0])
  if target:loot[name]=items[target]['id'];sources[name]=target
 except (ValueError,KeyError,TypeError):pass
if 'minecraft:wall_torch'in names and 'minecraft:torch'in items:
 loot['minecraft:wall_torch']=items['minecraft:torch']['id'];sources['minecraft:wall_torch']='minecraft:torch'
if 'minecraft:oak_leaves'in names and 'minecraft:apple'in items:
 loot['minecraft:oak_leaves']=items['minecraft:apple']['id'];sources['minecraft:oak_leaves']='minecraft:apple'
if 'minecraft:farmland'in names and 'minecraft:dirt'in items:
 loot['minecraft:farmland']=items['minecraft:dirt']['id'];sources['minecraft:farmland']='minecraft:dirt'
if 'minecraft:wheat'in names and 'minecraft:wheat'in items:
 loot['minecraft:wheat']=items['minecraft:wheat']['id'];sources['minecraft:wheat']='minecraft:wheat'
for bname in ['oak_door','oak_trapdoor','oak_slab','cobblestone_slab','stone_slab','oak_stairs','cobblestone_stairs','ladder','lantern','oak_fence','oak_fence_gate','white_bed','tnt','oak_sapling']:
 k='minecraft:'+bname
 if k in names and k in items:
  loot[k]=items[k]['id'];sources[k]=k
rows=sorted(data['items'],key=lambda r:r['id'])
assert [r['id']for r in rows]==list(range(len(rows))),'item ids must be dense'
assert len(rows)<0xFFFF and all(r['name']==items[r['name']]['name']for r in rows)
SLOTS={'HEAD':5,'CHEST':6,'LEGS':7,'FEET':8}
def fl(v):
 v=float(v)
 return 'f32::MAX' if v>=3.4e38 else repr(v)
tools=[None];tool_index={}
def tool(r):
 t=r.get('tool')
 if t is None:return 0
 rules=[]
 for rule in t['rules']:
  key='#'+rule['tag'] if 'tag' in rule else '|'.join(sorted(rule['blocks']))
  speed=rule.get('speed');correct=rule.get('correct')
  assert speed is None or speed>0
  rules.append((tool_sets.index(key),0.0 if speed is None else speed,-1 if correct is None else int(correct)))
 key=json.dumps([t['default_speed'],rules])
 if key not in tool_index:tool_index[key]=len(tools);tools.append((t['default_speed'],rules))
 return tool_index[key]
profiles={};item_profile=[];item_state=[];changed_states=[]
for r in rows:
 n=r['name'];at=r['attributes']
 flags=(1 if n.endswith('_sword')else 0)|(2 if n.endswith('_pickaxe')else 0)|(4 if n.endswith('_axe')else 0)|(8 if n.endswith('_shovel')else 0)|(16 if n.endswith('_hoe')else 0)|(32 if r.get('swappable',True)else 0)|(64 if r.get('damage_on_hurt',True)else 0)
 prof=(r['max'],r['durability'],SLOTS.get(r['slot'],0),fl(at.get('minecraft:armor',0)),fl(at.get('minecraft:armor_toughness',0)),repr(float(at.get('minecraft:knockback_resistance',0))),fl(1+at.get('minecraft:attack_damage',0)),fl(round(float(at.get('minecraft:attack_speed',0)),6)),r['mine_cost'],r['attack_cost'],flags,tool(r))
 profiles.setdefault(prof,len(profiles));item_profile.append(profiles[prof])
 state=blocks[r['block']] if r.get('block') else 0xFFFF
 if n in blocks and blocks[n]!=state:changed_states.append((n,blocks[n],state))
 item_state.append(0 if r['id']==0 else state)
assert len(profiles)<256 and len(tools)<256
pool=[r['name']for r in rows];name_end=[0]
for n in pool:name_end.append(name_end[-1]+len(n))
def fnv(s):
 h=0x811C9DC5
 for c in s.encode():h=((h^c)*0x01000193)&0xFFFFFFFF
 return h
TABLE=4096;assert 2*len(rows)<TABLE;table=[0]*TABLE
for i,n in enumerate(pool):
 h=fnv(n)&(TABLE-1)
 while table[h]:h=(h+1)&(TABLE-1)
 table[h]=i+1
def chunks(xs,n=48):
 for i in range(0,len(xs),n):yield','.join(map(str,xs[i:i+n]))+','
lines=['// Numeric/identifier facts from Items777Catalog; no game assets or implementation.','// Regenerate with scripts/generate_item_catalog.py.',f'pub const ITEM_COUNT: usize = {len(rows)};','#[rustfmt::skip]',f'pub(crate) static ITEM_PROFILES: [Profile; {len(profiles)}] = [']
for prof in sorted(profiles,key=profiles.get):
 lines.append('Profile { '+', '.join(f'{k}: {v}'for k,v in zip(['max_count','max_damage','armor_slot','armor','toughness','resistance','attack','speed','mine_cost','attack_cost','flags','tool'],prof))+' },')
lines+=['];','#[rustfmt::skip]',f'pub(crate) static TOOLS: [ToolInfo; {len(tools)}] = [','ToolInfo { default_speed: 1.0, rules: &[] },']
for speed,rules in tools[1:]:
 lines.append(f'ToolInfo {{ default_speed: {fl(speed)}, rules: &['+', '.join(f'ToolRule {{ set: {s}, speed: {fl(v)}, correct: {c} }}'for s,v,c in rules)+'] },')
lines.append('];')
for name,ty,xs in [('ITEM_PROFILE','u8',item_profile),('ITEM_STATE','u16',item_state),('ITEM_NAME_END','u32',name_end),('ITEM_NAME_TABLE','u16',table)]:
 lines+=['#[rustfmt::skip]',f'pub(crate) static {name}: [{ty}; {len(xs)}] = [',*chunks(xs),'];']
lines+=['#[rustfmt::skip]','pub(crate) static ITEM_NAME_POOL: &str = concat!(',*[json.dumps(''.join(pool[i:i+24]))+','for i in range(0,len(pool),24)],');']
lines+= [f'pub const KNOCKBACK_ATTRIBUTE: i32 = {data["knockback_attribute"]};',f'pub const DAMAGE_COMPONENT: i32 = {data["damage_component"]};',f'pub const ITEM_ENTITY: i32 = {data["item_entity"]};',f'pub const ITEM_SERIALIZER: i32 = {data["item_serializer"]};']
Path('crates/protocol-777/src/item_catalog.rs').write_text('\n'.join(lines)+'\n')
Path('crates/sessions/data/block_loot.json').write_text(json.dumps(loot,indent=2)+'\n')
Path('evidence').mkdir(exist_ok=True);Path('evidence/m4b-loot-catalog.json').write_text(json.dumps(dict(supported=sources,deferred=sorted(names-set(loot)),scope='Derived deterministic single-pool loot without enchantments/explosion; unsupported functions and random/multi-pool rules deferred. Harvest tool checks are separate.'),indent=2)+'\n')
print(len(rows),'item facts;',len(profiles),'profiles;',len(tools)-1,'tools;',len(loot),'deterministic block loot rules');print('BlockItem states differing from same-name default:',changed_states)
