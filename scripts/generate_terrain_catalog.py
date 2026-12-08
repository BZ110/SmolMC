#!/usr/bin/env python3
"""Generate compact protocol-777 block-state facts from original actual-runtime adapter output.

Inputs are operator-owned: the `Terrain777Catalog` export (every state, with property
value order), the `Items777Catalog` export (tool rule block sets) and the private
reference tag JSON. Only numeric identifiers, names, collision boxes and derived
memberships are emitted; no assets, JSON bodies or Mojang implementation.

Layout (all static, O(1) by state id, no per-lookup allocation):
  STATE_BLOCK/STATE_SHAPE/STATE_LIGHT  dense per-state block index, interned shape, light byte
  BLOCKS                               per-block name, id range, hardness, item, flags, tool sets
  SHAPE_START/BOXES                    interned collision shapes
  PROPERTY_DEFS/SCHEMAS/PROP_*         property value order (state strides) and interned strings
  NAME_TABLE                           FNV-1a open-addressing block-name index
"""
import argparse, json, math
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument('--candidates', type=Path, required=True, help='Terrain777Catalog export')
p.add_argument('--items', type=Path, required=True, help='Items777Catalog export')
p.add_argument('--reference', type=Path, default=Path('unz'))
a = p.parse_args()

export = json.loads(a.candidates.read_text())
states = sorted(export['states'], key=lambda r: r['id'])
defs = export['properties']
assert [r['id'] for r in states] == list(range(len(states))), 'state ids must be dense'
N = len(states)
assert N < 0xFFFF


def tag(name, seen=frozenset()):
    if name in seen:
        raise ValueError('cyclic reference tag')
    data = json.loads((a.reference / 'data/minecraft/tags/block' / f'{name}.json').read_text())
    out = set()
    for v in data['values']:
        if isinstance(v, dict):
            v = v['id']
        if v.startswith('#'):
            out |= tag(v.removeprefix('#minecraft:'), seen | {name})
        else:
            out.add(v)
    return out


# Blocks in registry order; every block's states are one contiguous id range.
blocks = []
by_name = {}
for r in states:
    n = r['name']
    if n not in by_name:
        by_name[n] = len(blocks)
        blocks.append(dict(name=n, first=r['id'], count=0, default=None, rows=[]))
    b = blocks[by_name[n]]
    assert r['id'] == b['first'] + b['count'], f'non-contiguous {n}'
    b['count'] += 1
    b['rows'].append(r)
    if r['default']:
        b['default'] = r['id']
assert len(blocks) == len(defs) and len(blocks) < 0xFFFF

# Tool rule block sets referenced by item Tool components, as membership bits.
items = json.loads(a.items.read_text())['items']
set_keys = set()
for it in items:
    for rule in (it.get('tool') or {}).get('rules', []):
        set_keys.add('#' + rule['tag'] if 'tag' in rule else '|'.join(sorted(rule['blocks'])))
set_keys = sorted(set_keys)
assert len(set_keys) <= 32
members = {k: tag(k[len('#minecraft:'):]) if k.startswith('#') else set(k.split('|')) for k in set_keys}


def const_name(k):
    k = k.lstrip('#').replace('minecraft:', '')
    return ''.join(c.upper() if c.isalnum() else '_' for c in k)


# Property definitions in StateDefinition order (alphabetical keys; last varies fastest).
prop_defs = {}
schemas = {}
block_schema = []
for b in blocks:
    ps = defs[b['name']]
    ids = []
    for pn, vals in ps:
        key = json.dumps([pn, vals])
        prop_defs.setdefault(key, len(prop_defs))
        ids.append(prop_defs[key])
    assert len(ids) <= 8
    skey = tuple(ids)
    schemas.setdefault(skey, len(schemas))
    block_schema.append(schemas[skey])
    # The stride formula must reproduce every state id.
    for r in b['rows']:
        off = 0
        for pn, vals in ps:
            off = off * len(vals) + vals.index(r['properties'][pn])
        assert b['first'] + off == r['id'], r
    assert b['count'] == math.prod(len(v) for _, v in ps)
assert len(schemas) < 256 and len(prop_defs) < 256
prop_list = [json.loads(k) for k in sorted(prop_defs, key=prop_defs.get)]
schema_list = sorted(schemas, key=schemas.get)

# Interned property strings per schema (sorted `key=value` joined by commas).
pool = []
prop_end = [0]
schema_start = []
for skey in schema_list:
    schema_start.append(len(prop_end) - 1)
    ps = [prop_list[i] for i in skey]
    total = math.prod(len(v) for _, v in ps)
    for off in range(total):
        idx = []
        rem = off
        for _, vals in reversed(ps):
            idx.append(rem % len(vals))
            rem //= len(vals)
        idx.reverse()
        s = ','.join(f'{pn}={vals[i]}' for (pn, vals), i in zip(ps, idx))
        pool.append(s)
        prop_end.append(prop_end[-1] + len(s))
assert len(prop_end) < 0xFFFF
pool_text = ''.join(pool)
for b, sch in zip(blocks, block_schema):
    for r in b['rows']:
        want = ','.join(k + '=' + v for k, v in sorted(r['properties'].items()))
        assert pool[schema_start[sch] + r['id'] - b['first']] == want, (r['id'], want)

# Interned collision shapes; shape 0 is empty and shape 1 the full cube.
shape_index = {'[]': 0, json.dumps([[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]): 1}
state_shape = []
state_light = []
for r in states:
    key = json.dumps([[float(v) for v in bx] for bx in r['boxes']])
    shape_index.setdefault(key, len(shape_index))
    sid = shape_index[key]
    assert r['solid'] == (sid == 1), r
    assert 0 <= r['opacity'] <= 15 and 0 <= r['emission'] <= 15
    state_shape.append(sid)
    state_light.append(r['opacity'] << 4 | r['emission'])
shapes = [json.loads(k) for k in sorted(shape_index, key=shape_index.get)]
shape_start = [0]
boxes = []
for sh in shapes:
    boxes.extend(sh)
    shape_start.append(len(boxes))
assert len(boxes) < 0xFFFF and all(-0.25 <= v <= 1.5 for bx in boxes for v in bx)


def fnv(s):
    h = 0x811C9DC5
    for c in s.encode():
        h = ((h ^ c) * 0x01000193) & 0xFFFFFFFF
    return h


TABLE = 4096
assert len(blocks) * 2 < TABLE
table = [0] * TABLE
probes = 0
for i, b in enumerate(blocks):
    h = fnv(b['name']) & (TABLE - 1)
    while table[h]:
        h = (h + 1) & (TABLE - 1)
        probes += 1
    table[h] = i + 1


def f(v):
    return repr(float(v))


def chunks(xs, n=32):
    for i in range(0, len(xs), n):
        yield ','.join(xs[i:i + n]) + ','


L = [
    '// Protocol-777 identifier/geometry/mining facts; actual runtime adapter and derived tags.',
    '// No game assets or implementation bodies. Regenerate with scripts/generate_terrain_catalog.py.',
    f'pub const STATE_COUNT: usize = {N};',
    f'pub const BLOCK_COUNT: usize = {len(blocks)};',
    '/// Tool-rule block sets (`#tag` or direct block list) in membership-bit order.',
    f'pub static TOOL_SETS: [&str; {len(set_keys)}] = [' + ', '.join(json.dumps(k) for k in set_keys) + '];',
]
L.append('/// Membership bits of [`TOOL_SETS`].')
L.append('pub mod tool_set {')
for i, k in enumerate(set_keys):
    L.append(f'    pub const {const_name(k)}: u32 = 1 << {i};')
L.append('}')
L += ['#[rustfmt::skip]', f'pub static BLOCKS: [BlockRow; {len(blocks)}] = [']
for i, b in enumerate(blocks):
    r0 = b['rows'][0]
    for r in b['rows']:
        assert (r['hardness'], r['requires_tool'], r['item'], r['replaceable'], r['block_id']) == \
            (r0['hardness'], r0['requires_tool'], r0['item'], r0['replaceable'], i)
    flags = (1 if r0['requires_tool'] else 0) | (2 if r0['replaceable'] else 0) | \
        (4 if any(r['block_entity'] for r in b['rows']) else 0)
    tools = sum(1 << j for j, k in enumerate(set_keys) if b['name'] in members[k])
    assert b['default'] is not None and 0 <= r0['item'] < 0xFFFF
    L.append(f'BlockRow {{ name: {json.dumps(b["name"])}, first: {b["first"]}, default: {b["default"]}, '
             f'hardness: {f(r0["hardness"])}, item: {r0["item"]}, schema: {block_schema[i]}, flags: {flags}, tools: {tools} }},')
L.append('];')
L += ['#[rustfmt::skip]', f'pub(crate) static PROPERTY_DEFS: [(&str, &[&str]); {len(prop_list)}] = [']
L += [f'({json.dumps(pn)}, &[' + ', '.join(json.dumps(v) for v in vals) + ']),' for pn, vals in prop_list]
L.append('];')
L += ['#[rustfmt::skip]', f'pub(crate) static SCHEMAS: [&[u8]; {len(schema_list)}] = [']
L += ['&[' + ', '.join(map(str, s)) + '],' for s in schema_list]
L.append('];')
L += ['#[rustfmt::skip]', f'pub(crate) static SCHEMA_START: [u16; {len(schema_start)}] = [']
L += list(chunks([str(x) for x in schema_start]))
L.append('];')
L += ['#[rustfmt::skip]', f'pub(crate) static PROP_END: [u32; {len(prop_end)}] = [']
L += list(chunks([str(x) for x in prop_end]))
L.append('];')
L.append('#[rustfmt::skip]')
L.append('pub(crate) static PROP_POOL: &str = concat!(')
for i in range(0, len(pool), 16):
    L.append(json.dumps(''.join(pool[i:i + 16])) + ',')
L.append(');')
L += ['#[rustfmt::skip]', f'pub(crate) static SHAPE_START: [u16; {len(shape_start)}] = [']
L += list(chunks([str(x) for x in shape_start]))
L.append('];')
L += ['#[rustfmt::skip]', f'pub(crate) static BOXES: [[f64; 6]; {len(boxes)}] = [']
L += ['[' + ','.join(f(v) for v in bx) + '],' for bx in boxes]
L.append('];')
for name, ty, xs in [('STATE_BLOCK', 'u16', [str(by_name[r['name']]) for r in states]),
                     ('STATE_SHAPE', 'u16', [str(x) for x in state_shape]),
                     ('STATE_LIGHT', 'u8', [str(x) for x in state_light]),
                     ('NAME_TABLE', 'u16', [str(x) for x in table])]:
    L += ['#[rustfmt::skip]', f'pub(crate) static {name}: [{ty}; {len(xs)}] = [']
    L += list(chunks(xs, 48))
    L.append('];')
Path('crates/world/src/block_catalog.rs').write_text('\n'.join(L) + '\n')

# Client-synchronised block tags (registry ids) for mining prediction and checks.
names = [
    'mineable/pickaxe', 'mineable/axe', 'mineable/shovel', 'mineable/hoe',
    'incorrect_for_iron_tool', 'sword_efficient', 'sword_instantly_mines',
    'incorrect_for_wooden_tool', 'incorrect_for_stone_tool', 'incorrect_for_diamond_tool',
    'incorrect_for_copper_tool', 'incorrect_for_gold_tool', 'incorrect_for_netherite_tool',
    'shears_extreme_breaking_speed', 'shears_major_breaking_speed', 'shears_minor_breaking_speed',
    'climbable', 'fences', 'wooden_fences', 'fence_gates',
    'doors', 'wooden_doors', 'trapdoors', 'wooden_trapdoors',
    'beds', 'leaves', 'slabs', 'wooden_slabs', 'stairs', 'wooden_stairs',
    'fire', 'fall_damage_resetting', 'replaceable', 'crops', 'saplings',
]
ids = {b['name']: i for i, b in enumerate(blocks)}
Path('crates/sessions/data/mining_tags.json').write_text(json.dumps(
    {'minecraft:' + n: sorted(ids[m] for m in tag(n) if m in ids) for n in names}, indent=2) + '\n')
print(f'Generated {N} states, {len(blocks)} blocks, {len(shapes)} shapes/{len(boxes)} boxes, '
      f'{len(schema_list)} schemas/{len(pool)} property strings ({len(pool_text)} bytes), '
      f'{len(set_keys)} tool sets, {len(names)} client tags, {probes} name-table probe steps')
