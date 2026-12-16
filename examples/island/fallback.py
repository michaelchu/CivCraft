from pathlib import Path
from itertools import product

out=Path('shots/showcase')
tiles=(out/'world.map').read_text().split()
# The fallback study uses the same world without overlays. Give each
# otherwise unsupported land/deep-water corner layout its own junction.
soil=dict(zip('abfnjwhmvizr','gpgtgggggttd'))
tiles=[soil.get(t[0].lower(),t[0].lower()) for t in tiles]
def junction(x,y):
    i=y*120+x//2
    return i-240,i-120,i,i-121
slots=[junction(x,y) for y in range(6,238,4) for x in range(2,240,4)]
cases=[q for q in product('gdptcso',repeat=4) if set(q)&set('gdpt') and set(q)&set('so')]
assert len(cases)==1696
# Use the closest existing soil and depth match to minimize edits.
for q in cases:
    site=min(slots,key=lambda s:sum(tiles[i]!=t for i,t in zip(s,q)))
    slots.remove(site)
    for i,t in zip(site,q):
        tiles[i]=t
(out/'fallback.map').write_text(''.join(t+'00'+ ('\n' if i%120==119 else ' ') for i,t in enumerate(tiles)))
