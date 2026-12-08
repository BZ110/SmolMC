#!/usr/bin/env python3
"""Enumerate AbstractContainerMenu.PICKUP_ALL branch/cap representatives.
Expected per-layout values remain independently specified in the scenario.
"""
from pathlib import Path
root=Path(__file__).resolve().parents[2]
rows=['// Source: AbstractContainerMenu.doClick PICKUP_ALL; see table_collection.rs.','cases! {']
for item,cap in [('cobblestone',64),('snowball',16),('ender_pearl',16)]:
    for name,button in [('asc',0),('desc',1),('negative',-1)]:
        for layout in ['CrossPartial','TwoPass','FullCursor','UnderCap','Occupied']:
            rows.append(f'    {item}_{name}_{layout.lower()}: "{item}",{cap},{button},{layout};')
rows.append('}')
(root/'crates/sessions/src/vanilla_likeness/items/table_collection_rows.rs').write_text('\n'.join(rows)+'\n')
