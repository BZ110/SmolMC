#!/usr/bin/env python3
"""Generate bounded registry/component and deterministic loot facts, no game assets.
Reads operator-owned reference JSON; rejects loot structures outside this subset.
"""
import json,re,argparse
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--items',type=Path,required=True);p.add_argument('--reference',type=Path,default=Path('unz'));a=p.parse_args()
data=json.loads(a.items.read_text());items={r['name']:r for r in data['items']}
states=Path('crates/world/src/block_catalog.rs').read_text()
names=set(re.findall(r'name: "([^"]+)"',states)) - {'minecraft:chest','minecraft:furnace'}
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
gear={n for n in items if (n in ['minecraft:wooden_sword','minecraft:stone_sword','minecraft:iron_sword','minecraft:diamond_sword','minecraft:wooden_shovel','minecraft:stone_shovel','minecraft:iron_shovel','minecraft:diamond_shovel','minecraft:wooden_pickaxe','minecraft:stone_pickaxe','minecraft:iron_pickaxe','minecraft:diamond_pickaxe','minecraft:wooden_axe','minecraft:stone_axe','minecraft:iron_axe','minecraft:diamond_axe','minecraft:wooden_hoe','minecraft:stone_hoe','minecraft:iron_hoe','minecraft:diamond_hoe']or any(n==f'minecraft:{m}_{s}'for m in ['leather','iron','diamond','netherite']for s in ['helmet','chestplate','leggings','boots']))}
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
craft_items={
 'minecraft:stick','minecraft:charcoal','minecraft:iron_ingot','minecraft:gold_ingot','minecraft:raw_gold','minecraft:copper_ingot',
 'minecraft:chest','minecraft:furnace','minecraft:torch','minecraft:oak_door',
 'minecraft:apple','minecraft:bread','minecraft:wheat','minecraft:potato','minecraft:baked_potato','minecraft:beef','minecraft:cooked_beef','minecraft:golden_apple','minecraft:enchanted_golden_apple',
 'minecraft:porkchop','minecraft:cooked_porkchop','minecraft:mutton','minecraft:cooked_mutton','minecraft:leather','minecraft:rotten_flesh','minecraft:bone',
 'minecraft:shield','minecraft:bow','minecraft:arrow','minecraft:string','minecraft:flint','minecraft:feather','minecraft:flint_and_steel','minecraft:iron_nugget','minecraft:gunpowder',
 'minecraft:oak_trapdoor','minecraft:oak_slab','minecraft:cobblestone_slab','minecraft:stone_slab','minecraft:oak_stairs','minecraft:cobblestone_stairs',
 'minecraft:ladder','minecraft:lantern','minecraft:oak_fence','minecraft:oak_fence_gate','minecraft:white_bed','minecraft:tnt','minecraft:gravel','minecraft:glass',
 'minecraft:bucket','minecraft:water_bucket','minecraft:lava_bucket','minecraft:milk_bucket','minecraft:shears','minecraft:ender_pearl','minecraft:snowball','minecraft:egg','minecraft:fishing_rod','minecraft:fire_charge',
 'minecraft:potion','minecraft:splash_potion','minecraft:wheat_seeds','minecraft:bone_meal','minecraft:oak_sapling','minecraft:white_wool',
 'minecraft:cow_spawn_egg','minecraft:pig_spawn_egg','minecraft:sheep_spawn_egg','minecraft:zombie_spawn_egg','minecraft:skeleton_spawn_egg','minecraft:creeper_spawn_egg'
}
allowed=names|gear|craft_items|set(sources.values())|{n for n in items if n.endswith("_dye")};rows=[items[n]for n in sorted(allowed)if n in items and items[n]['id']!=0]
lines=['// Numeric/identifier facts from Items777Catalog; no game assets or implementation.','#[rustfmt::skip]','pub static ITEMS: &[ItemInfo] = &[']
for r in sorted(rows,key=lambda r:r['id']):
 n=r['name'];at=r['attributes'];slot={'HEAD':5,'CHEST':6,'LEGS':7,'FEET':8}.get(r['slot'],0)if n in gear else 0
 state=next((int(m[0])for m in re.findall(r'StateInfo \{ id: (\d+), name: "'+re.escape(n)+r'",[^\n]*?default: (true|false)',states)if m[1]=='true'),-1)
 fields=dict(id=r['id'],name=json.dumps(n),max_count=r['max'],max_damage=r['durability'],armor_slot=slot,armor=float(at.get('minecraft:armor',0)),toughness=float(at.get('minecraft:armor_toughness',0)),resistance=float(at.get('minecraft:knockback_resistance',0)),attack=float(1+at.get('minecraft:attack_damage',0)),speed=round(float(at.get('minecraft:attack_speed',0)),6),mine_cost=r['mine_cost']if n in gear else 0,attack_cost=r['attack_cost']if n in gear else 0,state=state,sword=str(n.endswith('_sword')).lower(),pickaxe=str(n.endswith('_pickaxe')).lower(),axe=str(n.endswith('_axe')).lower(),shovel=str(n.endswith('_shovel')).lower())
 lines.append('ItemInfo { '+', '.join(f'{k}: {v}'for k,v in fields.items())+' },')
lines+= ['];',f'pub const KNOCKBACK_ATTRIBUTE: i32 = {data["knockback_attribute"]};',f'pub const DAMAGE_COMPONENT: i32 = {data["damage_component"]};',f'pub const ITEM_ENTITY: i32 = {data["item_entity"]};',f'pub const ITEM_SERIALIZER: i32 = {data["item_serializer"]};']
Path('crates/protocol-777/src/item_catalog.rs').write_text('\n'.join(lines)+'\n')
Path('crates/sessions/data/block_loot.json').write_text(json.dumps(loot,indent=2)+'\n')
Path('evidence/m4b-loot-catalog.json').write_text(json.dumps(dict(supported=sources,deferred=sorted(names-set(loot)),scope='Derived deterministic single-pool loot without enchantments/explosion; unsupported functions and random/multi-pool rules deferred. Harvest tool checks are separate.'),indent=2)+'\n')
print(len(rows),'item facts;',len(loot),'deterministic block loot rules')
