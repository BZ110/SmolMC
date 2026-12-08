#!/usr/bin/env python3
"""Reviewed Animal.mobInteract delegates; generate positive foods for both hands."""
import json
from pathlib import Path
root=Path(__file__).resolve().parents[2]
# These subclasses directly delegate feeding to Animal.mobInteract; overrides
# for buckets, shears, saddles etc. don't intercept stone or the selected food.
animals=('cow','sheep','pig','chicken','goat','rabbit','turtle','frog','sniffer')
rows=['// Generated from 26.3 tags/item/*_food.json, reviewed delegate classes.', 'cases! {']
for a in animals:
    v=json.loads((root/f'unz/data/minecraft/tags/item/{a}_food.json').read_text())['values']
    assert len(v)==len(set(v)) and all(x.startswith('minecraft:') for x in v)
    for food in v:
        food=food.split(':')[1]
        for off in (False,True):
            rows.append(f'    {a}_{food}_{"offhand" if off else "mainhand"}: "{a}","{food}",{str(off).lower()};')
rows.append('}')
(root/'crates/sessions/src/vanilla_likeness/entities/animal_food_matrix_rows.rs').write_text('\n'.join(rows)+'\n')
