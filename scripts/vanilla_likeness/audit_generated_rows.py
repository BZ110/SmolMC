#!/usr/bin/env python3
"""Cross-check existing generated test rows directly against source inputs.
No generator invocation, no output-source mutation, no independent approval.
Does not certify fixtures, assertions, Java decompilation or runtime behavior.
"""
import json
import re
from pathlib import Path
from collections import Counter
from itertools import product
ROOT=Path(__file__).resolve().parents[2]
J=ROOT/'unz/net/minecraft'
D=ROOT/'unz/data/minecraft'
T=ROOT/'crates/sessions/src/vanilla_likeness'
assert json.loads((ROOT/'unz/version.json').read_text())['id']=='26.3'

def unique_equal(observed,expected,name):
    o,e=Counter(observed),Counter(expected)
    assert o==e,(name,'unexpected',o-e,'missing',e-o)
    assert all(n==1 for n in o.values()),(name,'duplicates')
    return len(o)

def bare(s):
    assert s.startswith('minecraft:');return s.split(':',1)[1]

report={}
# Every selected axe rule and all axes, exactly once, with exact sound.
observed=[(a,b,c,d) for a,b,c,d in re.findall(r'^\s*\w+: "([^"]+)", "([^"]+)", "([^"]*)", "([^"]+)";', (T/'blocks/transform_matrix_rows.rs').read_text(),re.M)]
expected=[]
for group in json.loads((D/'block_transformer/axe.json').read_text()):
    for row in group['block_state_provider']['rules']:
        source=row['then']['source'];props=source.get('properties',{})
        if props not in ({},{'axis':'y'}):continue
        assert row['if_true']['type']=='minecraft:matching_blocks' and row['then']['type']=='minecraft:copy_properties'
        assert group['item_damage_per_use']==1
        expected.extend((bare(row['if_true']['blocks']),bare(source['id']),axis,group['sound']) for axis in ('xyz' if props else ('',)))
report['axe_exact_rule_axis_sound_rows']=unique_equal(observed,expected,'axe')
# Candle registry membership and valid action/count matrix.
candle_java=(J/'world/level/block/CandleBlock.java').read_text()
lo=int(re.search(r'MIN_CANDLES = (\d+);',candle_java)[1]);hi=int(re.search(r'MAX_CANDLES = (\d+);',candle_java)[1])
blocks=[bare(v) for v in json.loads((D/'tags/block/candles.json').read_text())['values']]
observed=[(b,int(n),a) for b,n,a in re.findall(r'^\s*\w+: "([^"]+)", (\d+), (\w+);',(T/'blocks/candle_matrix_rows.rs').read_text(),re.M)]
expected=[(b,n,a) for b,n in product(blocks,range(lo,hi+1)) for a in ['Ignite','Extinguish','Charge']+(['Stack'] if n<hi else [])]
report['candle_tag_count_action_rows']=unique_equal(observed,expected,'candle')
# Audit declared species scope; each exact food tag member and hand.
observed=[(a,b,c=='true') for a,b,c in re.findall(r'^\s*\w+: "([^"]+)","([^"]+)",(true|false);',(T/'entities/animal_food_matrix_rows.rs').read_text(),re.M)]
species={'cow','sheep','pig','chicken','goat','rabbit','turtle','frog','sniffer'}
assert {a for a,_,_ in observed}==species
expected=[(a,bare(b),hand) for a in sorted(species) for b in json.loads((D/f'tags/item/{a}_food.json').read_text())['values'] for hand in (False,True)]
report['animal_food_tag_hand_rows']=unique_equal(observed,expected,'animal food')
# Note instrument enum membership, note property bounds, pitch/head/cover coverage.
notes=(T/'blocks/note_instruments_rows.rs').read_text();enum=(J/'world/level/block/state/properties/NoteBlockInstrument.java').read_text()
base=set(re.findall(r'\("([a-z_]+)", SoundEvents\.\w+, NoteBlockInstrument.Type.BASE_BLOCK\)',enum));heads=set(re.findall(r'\("([a-z_]+)", SoundEvents\.\w+, NoteBlockInstrument.Type.MOB_HEAD\)',enum))
properties=(J/'world/level/block/state/properties/BlockStateProperties.java').read_text()
assert re.search(r'IntegerProperty NOTE = IntegerProperty.create\("note", 0, 24\)',properties)
base_text,remaining=notes.split('top!{');head_text,cover_text=remaining.split('covers!{')
base_rows=re.findall(r'\(\w+,"(\w+)","(\w+)",(\d+)\)',base_text)
head_rows=re.findall(r'\(\w+,"(\w+)","(\w+)",(\d+)\)',head_text)
cover_rows=re.findall(r'\(\w+,"(\w+)","(\w+)"\)',cover_text)
report['note_base_enum_pitch_rows']=unique_equal([(i,int(n)) for _,i,n in base_rows],list(product(base,range(25))),'note base')
report['note_head_enum_pitch_rows']=unique_equal([(i,int(n)) for _,i,n in head_rows],list(product(heads,[0,11,23,24])),'note head')
report['note_cover_enum_rows']=unique_equal([i for _,i in cover_rows],list(base),'note covers')
base_mapping={i:b for b,i,_ in base_rows};assert len(set((b,i) for b,i,_ in base_rows))==len(base)
assert all(base_mapping[i]==b for b,i in cover_rows)
# Positive wearable branch: parse item declarations, verify equipment slots,
# source item, comparison armor, mode and hand combinations. Restricted rows
# are checked for duplicate/full hand coverage only; full eligibility audit
# requires tracing allowed entity types and Item.use dispatch.
items=(J/'world/item/Items.java').read_text()
armors={name.lower():typ.lower() for name,typ in re.findall(r'public static final Item (\w+) = [^\n]*?\.humanoidArmor\(ArmorMaterials\.\w+, ArmorType\.(\w+)\)',items)}
assert re.search(r'Item ELYTRA = [^\n]*?Equippable.builder\(EquipmentSlot.CHEST\)',items);armors['elytra']='chestplate'
slot={'helmet':5,'chestplate':6,'leggings':7,'boots':8}
equip=(T/'items/equip_use_matrix_rows.rs').read_text();positive,negative=equip.split('rejected!(')
rows=re.findall(r'\(\w+,"(\w+)",(\d+),Old::(Empty|Same|Other\("\w+"\)),(true|false),(true|false)\)',positive)
observed=[(name,int(s),old,off=='true',creative=='true') for name,s,old,off,creative in rows]
expected=[]
for name,kind in armors.items():
    other=('diamond_' if name.startswith('iron_') else 'iron_')+kind
    expected.extend((name,slot[kind],old,off,creative) for old,off,creative in product(['Empty','Same',f'Other("{other}")'],(False,True),(False,True)))
report['equip_positive_rows']=unique_equal(observed,expected,'equip positive')
restricted=re.findall(r'\(\w+,"(\w+)",(true|false)\)',negative)
report['equip_restricted_hand_rows_only']=unique_equal([(i,h=='true') for i,h in restricted],list(product({i for i,_ in restricted},(False,True))),'equip restricted hand coverage')
assert report['equip_restricted_hand_rows_only']==106
print(json.dumps({'status':'author_side_source_row_crosscheck_not_approval','rows':report,'limits':['note instrument-to-block mapping not independently reconstructed here','restricted gear eligibility not certified by hand coverage','no fixture or protocol behavior verification']},indent=2))
