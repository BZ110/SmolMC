#!/usr/bin/env python3
"""Author-side cross-check of candidate inventory matrix arithmetic against unz.

This is a separate calculation, not independent reviewer approval. It checks
rows and expected literal tuples, not harness behavior or arbitrary Java source.
Fail closed if relevant Java or Rust expression shapes change.
"""
from pathlib import Path
import re
import json

ROOT = Path(__file__).resolve().parents[2]
JAVA = ROOT / 'unz/net/minecraft'
RS = ROOT / 'crates/sessions/src/vanilla_likeness/items'
menu = (JAVA / 'world/inventory/AbstractContainerMenu.java').read_text()
slot = (JAVA / 'world/inventory/Slot.java').read_text()
items = (JAVA / 'world/item/Items.java').read_text()
components = (JAVA / 'core/component/DataComponents.java').read_text()
for token in ['carried.getCount() < carried.getMaxStackSize()',
              'pass != 0 || itemStack.getCount() != itemStack.getMaxStackSize()',
              'buttonNum == 0 ? 0 : this.slots.size() - 1',
              'carried.getMaxStackSize() - carried.getCount(), player',
              'if (!carried.isEmpty() && (!slot.hasItem() || !slot.mayPickup(player)))',
              'Mth.floor((float) itemStack.getCount() / (float) quickCraftSlotsSize)',
              'remaining -= newCount - carry', 'if (this.quickcraftSlots.size() == 1)']:
    assert token in menu, token
assert 'item.copyWithCount(item.getMaxStackSize())' in slot
assert 'COMMON_ITEM_COMPONENTS = DataComponentMap.builder().set(DataComponents.MAX_STACK_SIZE, 64)' in components
caps = {'stone': 64}
for item in ['snowball', 'ender_pearl']:
    m = re.search(r'public static final Item ' + item.upper() + r' = [^\n]*?\.stacksTo\((\d+)\)', items)
    assert m, item
    caps[item] = int(m[1])
assert re.search(r'public static final Item BOW = [^\n]*?\.durability\(384\)', items)
assert 'this.component(DataComponents.MAX_STACK_SIZE, 1);' in (JAVA/'world/item/Item.java').read_text()
caps['bow'] = 1

# Literal expectations in pickup_boundaries.rs, checked rather than silently
# replacing the authored tuple with an oracle result.
pickup = (RS/'pickup_boundaries.rs').read_text()
layouts = {
    'OneFree': '(cap-1,[2,cap,3],if reverse{[2,cap,2]}else{[1,cap,3]},cap)',
    'TwoPass': '(1,[2,cap,3],[0,6,0],cap)',
    'FullCursor': '(cap,[2,cap,3],[2,cap,3],cap)',
    'UnderCap': '(1,[2,0,3],[0,0,0],6)',
    'CrossPartial': '(cap-4,[3,cap,3],if reverse{[2,cap,0]}else{[0,cap,2]},cap)',
}
for layout, shape in layouts.items():
    assert f'Layout::{layout}=>{shape}' in pickup, layout
assert 'send(b,&a,40,reverse as i8,PICKUP_ALL).await' in pickup
assert 'send(b,&a,36,reverse as i8,PICKUP_ALL).await' in pickup

def authored(layout, cap, reverse):
    if layout == 'OneFree': return cap-1, [2,cap,3], [2,cap,2] if reverse else [1,cap,3], cap
    if layout == 'TwoPass': return 1,[2,cap,3],[0,6,0],cap
    if layout == 'FullCursor': return cap,[2,cap,3],[2,cap,3],cap
    if layout == 'UnderCap': return 1,[2,0,3],[0,0,0],6
    if layout == 'CrossPartial': return cap-4,[3,cap,3],[2,cap,0] if reverse else [0,cap,2],cap
    raise AssertionError(layout)

def vanilla_pickup(cursor, counts, cap, reverse):
    slots = counts.copy()
    for full_allowed in (False, True):
        for i in (range(len(slots)-1,-1,-1) if reverse else range(len(slots))):
            if cursor >= cap: break
            if slots[i] and (full_allowed or slots[i] != cap):
                taken = min(slots[i], cap-cursor)
                slots[i] -= taken
                cursor += taken
    return slots,cursor

rows=[]
for m in re.finditer(r'^\s*(\w+): "(\w+)",(\d+),(true|false),(\w+);$',pickup,re.M):
    name,item,cap,reverse,layout=m.groups();cap=int(cap);reverse=reverse=='true'
    assert caps[item]==cap,name
    cursor,counts,expected,final=authored(layout,cap,reverse)
    assert vanilla_pickup(cursor,counts,cap,reverse)==(expected,final),name
    assert sum(counts)+cursor==sum(expected)+final,name
    rows.append({'name':name,'expected_slots':expected,'expected_cursor':final})
assert len(rows)==54,len(rows)

drag=(RS/'drag_boundaries.rs').read_text()
assert 'let share=if right{1}else{count/slots as i32};' in drag
assert 'let new=(old+share).min(cap);remaining-=new-old;' in drag
assert 'send(b,a,OUTSIDE,base+2,QUICK_CRAFT).await;' in drag
row2=[]
for m in re.finditer(r'^case!\((\w+), "(\w+)",(\d+),(\d+),(\d+),(\d+),(true|false)\);$',drag,re.M):
    name,item,cap,count,occupied,n,right=m.groups();cap,count,occupied,n=map(int,(cap,count,occupied,n));right=right=='true'
    assert cap==caps[item] and 2<=n<=count<=cap and 0<occupied<=cap,name
    # Derive from per-target copy, then check conservation separately.
    shares=[min(cap-old,1 if right else count//n) for old in [occupied]+[0]*(n-1)]
    result=[occupied+shares[0]]+shares[1:];cursor=count-sum(shares)
    assert 0<=cursor<=count and all(0<=x<=cap for x in result),name
    assert occupied+count==sum(result)+cursor,name
    row2.append({'name':name,'expected_slots':result,'expected_cursor':cursor})
assert len(row2)==36,len(row2)

clone=(RS/'clone_matrix.rs').read_text()
row3=[]
for m in re.finditer(r'^\s*\((\w+),"(\w+)",(\d+),(\d+),([^,]+),(true|false)\),$',clone,re.M):
    name,item,count,cap,button,creative=m.groups();cap=int(cap);count=int(count)
    assert caps[item]==cap and 0<count<=cap,name
    row3.append({'name':name,'expected_cursor':cap if creative=='true' else 0})
assert len(row3)==34,len(row3)
print(json.dumps({'status':'author_side_arithmetic_crosscheck_not_approval','pickup':rows,'drag':row2,'clone_including_stock':row3},indent=2))
