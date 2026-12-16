"""Validate the actual painter trace and build the local, server-free map viewer."""
import json
from itertools import product
from pathlib import Path
from junctions import layouts

out = Path('shots/showcase')
catalog = {}
def read(name):
    rows = {}
    for line in (out/(name+'.tsv')).read_text().splitlines():
        key,x,y = line.split('\t')
        rows[key] = [name,int(x),int(y)]
    for i,j in product(range(10),range(8)):
        assert (out/name/f'{i}-{j}.png').is_file()
    return rows


world, yields, fallback = map(read, ('world','yields','fallback'))
assert (out/'world.map').read_bytes()==(out/'yields.map').read_bytes()
assert {k for k in world if not k.startswith('tnt ')} == {k for k in yields if not k.startswith('tnt ')}
expected = set()
for feature in ['hills','mountains','volcano']:
    for suffix in ['', '-forest','-jungle'] + (['-snow'] if feature!='hills' else []):
        for i in range(15 if suffix in ('-forest','-jungle') else 16):
            expected.add(f'{feature}{suffix} {i//4} {i%4}')
for name, widths in [('vegetation',[4,6,4,5,6]), ('vegetation-plains',[0,0,5,5,6]),
                     ('vegetation-tundra',[0,0,4,5,6]), ('marsh',[4,5]), ('polar',[8,8])]:
    for group,width in enumerate(widths):
        for row,col in product([2*group,2*group+1],range(width)):
            expected.add(f'{name} {row} {col}')
for suffix in ['','-plains','-desert','-tundra']:
    expected.update(f'irrigation{suffix} {i}' for i in range(16))
for name in ['floodplains','river-Mountain','river-Delta']:
    expected.update(f'{name} {i}' for i in range(1,16))
expected.update(f'tnt {i}' for i in range(18))
assert len(expected)==459
assert expected=={k for k in yields if not k.startswith('ground ')},expected-yields.keys()

def ground(source):
    result = {}
    for key,xy in source.items():
        if key.startswith('ground '):
            tiles,v = key[8:].split('] ')
            result[''.join(s[0].lower() for s in tiles.split(', ')),int(v)] = (tiles,xy)
    return result

native, extra = ground(world), ground(fallback)
targets=set(layouts())
assert targets<=native.keys(), targets-native.keys()
assert len(targets)==1251
assert {q for q,v in native.keys()|extra.keys()}=={''.join(q) for q in product('gdptcso',repeat=4)}

def add(group,title,point):
    catalog.setdefault(group,[]).append([title,*point])
for key in sorted(expected,key=lambda key:(key.split()[0],*map(int,key.split()[1:]))):
    role,*cell=key.split()
    if role=='vegetation' and int(cell[0])<4:
        role='jungle'
    role=role.replace('vegetation','forest')
    if role=='tnt':
        role='Terrain yields'
    label = 'Row '+cell[0]+' · Column '+cell[1] if len(cell)==2 else 'Cell '+cell[0]
    add(role.replace('-',' ').capitalize(),label,(yields if role=='Terrain yields' else world)[key])
for q,v in sorted(targets):
    tiles,point=native[q,v]
    group = ('Interiors' if len(set(q))==1 else 'Water depths' if set(q)<=set('cso')
             else 'Shorelines' if 'c' in q else 'Inland blends')
    add(group,tiles+' · '+str(v),point)
for q in sorted({q for q,v in extra if set(q)&set('gdpt') and set(q)&set('so')}):
    tiles,point=extra[q,0]
    add('Deep water beside land',tiles,point)
for name in catalog:
    assert len(catalog[name])>0
page=Path(__file__).with_name('showcase.html').read_text()
(out/'index.html').write_text(page.replace('/*CATALOG*/',json.dumps(catalog)))
report = ['# Terrain showcase','', 'The main capture covers all 1,251 native ground targets, including 195 interiors and 1,056 mixed selections. The supplementary capture tests the 1,696 direct land–deep-water layouts. Together they cover all 2,401 ordered four-corner layouts across seven base types.','','The game selected all 459 reachable overlay, ice and yield cells across the two yield settings. Six fully connected wooded relief masks and 74 vegetation/marsh padding cells are unreachable. Reflections introduced by the repeat detector are logged but are not separate source sprites. Selections can be partly covered by foreground art.','','| Family | Verified |','|---|---:|']
report += [f'| {name} | {len(values)} |' for name,values in catalog.items()]
(out/'coverage.md').write_text('\n'.join(report)+'\n')
print('\n'.join(report))
