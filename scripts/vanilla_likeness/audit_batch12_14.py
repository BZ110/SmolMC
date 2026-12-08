#!/usr/bin/env python3
"""Separate static cross-check; NOT independent reviewer approval or runtime verification."""
from pathlib import Path
from collections import defaultdict
import re
R=Path(__file__).resolve().parents[2]
U=R/'unz/net/minecraft'; V=R/'crates/sessions/src/vanilla_likeness'
# Walk constructor calls and extract actual ResourceKey strings, not names from original generator.
ids=dict(re.findall(r'ResourceKey<Block> (\w+) = create\("([^"]+)"\)',(U/'references/BlockIds.java').read_text()))
registered={}
for part in (U/'world/level/block/Blocks.java').read_text().split('public static final Block '):
    if 'new FlowerPotBlock(' not in part: continue
    name=part.split()[0]; plant=part.split('new FlowerPotBlock(Blocks.')[1].split(',')[0].lower()
    if name=='FLOWER_POT' or plant in ('open_eyeblossom','closed_eyeblossom'):continue
    key=part.split('register(BlockIds.')[1].split(',')[0]
    registered[plant]=ids[key]
observed=defaultdict(set)
for plant,pot,action in re.findall(r': "([^"]+)", "([^"]+)", (\w+);',(V/'blocks/potted_matrix_rows.rs').read_text()):
    assert registered[plant]==pot,(plant,pot); observed[plant].add(action)
assert set(observed)==set(registered) and all(x=={'Insert','Remove','Occupied'} for x in observed.values())
print('Pot mapping:',len(registered),'pairs,',sum(map(len,observed.values())),'unique branch rows')
# A separate list-based simulation of Java PICKUP_ALL, not Rust formulas.
rows=re.findall(r': "([^"]+)",(\d+),(-?\d+),(\w+);',(V/'items/table_collection_rows.rs').read_text())
assert len(rows)==45 and len(set(rows))==45
for item,cap,button,layout in rows:
    cap=int(cap); button=int(button)
    if layout in ('CrossPartial','Occupied'): carried=cap-4; slots=[3,cap,3]; want=[0,cap,2] if button==0 else [2,cap,0]; expected=cap
    elif layout=='TwoPass': carried=1; slots=[2,cap,3]; want=[0,6,0]; expected=cap
    elif layout=='FullCursor': carried=cap; slots=[2,cap,3]; want=slots[:]; expected=cap
    else: carried=1; slots=[2,0,3]; want=[0,0,0]; expected=6
    original=carried+sum(slots)
    for include_full in (False,True):
        order=range(3) if button==0 else range(2,-1,-1)
        for i in order:
            if slots[i]==cap and not include_full:continue
            count=min(slots[i],cap-carried); slots[i]-=count;carried+=count
    assert slots==want and carried==expected and carried+sum(slots)==original,(item,layout,button,slots,carried)
print('Table collection:',len(rows),'rows; independent arithmetic and conservation checks')
# Read the enum constructor list independently from original generator.
line=next(l for l in (U/'world/item/DyeColor.java').read_text().splitlines() if 'WHITE(0,' in l)
colors={piece.split('"')[1]:int(piece.split('(')[1].split(',')[0]) for piece in line.strip().rstrip(';').split('), ')}
assert len(colors)==16
actual=re.findall(r': "([^"]+)_dye",(\d+),(true|false),(true|false);',(V/'entities/sheep_dye_rows.rs').read_text())
assert len(actual)==64 and len(set(actual))==64
assert all(colors[n]==int(i) for n,i,_,_ in actual)
assert set(actual)=={(n,str(i),hand,mode) for n,i in colors.items() for hand in ('true','false') for mode in ('true','false')}
print('Dye registry:',len(colors),'IDs,',len(actual),'hand/mode rows')
