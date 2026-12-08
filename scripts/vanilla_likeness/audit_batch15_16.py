#!/usr/bin/env python3
"""Cross-check generated rows without importing the authoring generators.
Not independent reviewer approval; validates enumeration and selected rules.
"""
from pathlib import Path
import json,re,collections
r=Path(__file__).resolve().parents[2];j=r/'unz/net/minecraft';t=r/'crates/sessions/src/vanilla_likeness'
handler=(j/'server/network/ServerGamePacketListenerImpl.java').read_text().split('void handleSetCreativeModeSlot(')[1].split('@Override')[0]
assert 'packet.slotNum() >= 1 && packet.slotNum() <= 45' in handler
assert 'itemStack.getCount() <= itemStack.getMaxStackSize()' in handler
menu=(j/'world/inventory/InventoryMenu.java').read_text()
for rule in ('ARMOR_SLOT_START = 5','ARMOR_SLOT_END = 9','USE_ROW_SLOT_START = 36','USE_ROW_SLOT_END = 45','SHIELD_SLOT = 45'):
    assert rule in menu, rule
slots=re.findall(r'\(slot_\d+,(\d+),"([^"]+)",(\d+),"([^"]+)",(\d+)\)',(t/'items/creative_slot_rows.rs').read_text())
expected={i:('dirt',64,'cobblestone',2) for i in range(1,46)}
for i,part in enumerate(('helmet','chestplate','leggings','boots'),5):expected[i]=(f'iron_{part}',1,f'diamond_{part}',1)
assert len(slots)==45 and {int(i):(a,int(n),b,int(m)) for i,a,n,b,m in slots}==expected
print('45 creative slot cases match handler bounds and InventoryMenu mapping')
# Extract registration names from declaration lines and compare directly to
# generated names, then resolve actual registry ID literals independently.
items=(j/'world/item/Items.java').read_text()
entries={}
for m in re.finditer(r'public static final Item (\w+) = (.*?);\n(?=    (?:public static final Item|private|public|static)|\})',items,re.S):
    field,body=m.groups()
    if '.compostable(' not in body:continue
    match=re.search(r'\b(BlockItemIds|ItemIds)\.(\w+)',body);assert match,field
    kind,constant=match.groups();literal=next(x for x in (j/f'references/{kind}.java').read_text().splitlines() if re.search(r'\b'+constant+r'\s*=',x))
    strings=re.findall(r'"([a-z0-9_]+)"',literal);assert strings,constant
    provider=re.search(r'ContextIntProviders\.COMPOSTABLE_(\w+)\)',body)[1].lower()
    entries[strings[-1]]=provider
rows=re.findall(r'^\s*first_\w+: "([^"]+)"; // (\w+)$',(t/'blocks/compost_rows.rs').read_text(),re.M)
assert len(entries)==len(rows)==items.count('.compostable(')==122,(len(entries),len(rows))
assert dict(rows)==entries
for p in set(entries.values()):
    spec=json.loads((r/f'unz/data/minecraft/context_int_provider/compostable/{p}.json').read_text())
    if isinstance(spec,int):assert spec==1
    else:
        assert spec['cases'][0]['condition']['state']['level']=='0' and spec['cases'][0]['value']==1
        assert all(x['data'] in (0,1) for x in spec['default']['distribution'])
print('122 compostable rows and deterministic first-layer rules match source; provider counts:',dict(collections.Counter(entries.values())))
