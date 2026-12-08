#!/usr/bin/env python3
"""Derive deterministic first-layer compostable cases from Items and data.
Provider probabilities after the first layer are NOT deterministic; these
rows do not claim to verify their distribution. Fail on unparsed registration.
"""
from pathlib import Path
import re,json
root=Path(__file__).resolve().parents[2];java=root/'unz/net/minecraft';data=root/'unz/data/minecraft/context_int_provider/compostable'
items=(java/'world/item/Items.java').read_text()
ids={}
for cls in ['BlockItemIds','ItemIds']:
    text=(java/f'references/{cls}.java').read_text()
    ids[cls]={name:(second or first) for name,first,second in re.findall(r'\b(\w+)\s*=\s*(?:BlockItemId\.)?create\("([^"]+)"(?:,\s*"([^"]+)")?\);',text)}
rows=[]
for body in re.split(r'public static final Item \w+ = ',items)[1:]:
    if '.compostable(' not in body:continue
    assert body.count('.compostable(')==1,body[:100]
    m=re.match(r'register(?:Item|Block)\((BlockItemIds|ItemIds)\.(\w+)',body);assert m,body[:100]
    cls,name=m.groups();item=ids[cls][name]
    provider=re.search(r'\.compostable\(ContextIntProviders\.COMPOSTABLE_(\w+)\)',body)[1].lower()
    spec=json.loads((data/f'{provider}.json').read_text())
    if spec!=1:
        assert spec['type']=='minecraft:number_dispatcher'
        assert spec['cases']==[{'condition':{'type':'minecraft:match_block','blocks':'minecraft:composter','state':{'level':'0'}},'value':1}]
        assert {x['data'] for x in spec['default']['distribution']}=={0,1}
    rows.append((item,provider))
assert len(rows)==items.count('.compostable(')==len({x[0] for x in rows})
path=root/'crates/sessions/src/vanilla_likeness/blocks/compost_rows.rs'
path.write_text('// Source: Items.java and matching context_int_provider/compostable JSON.\nrows! {\n'+''.join(f'    first_{item}: "{item}"; // {provider}\n' for item,provider in rows)+'}\n')
print(len(rows),'deterministic first-layer cases')
