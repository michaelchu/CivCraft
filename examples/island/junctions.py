"""Native four-corner terrain choices for the showcase and its audit."""
from itertools import product

sheets = ["dgp", "dgc", "dpc", "pgc", "tgc"]

def variants(layout):
    types = set(layout)
    if len(types)==1:
        return range(dict(g=20,d=3,p=3,c=6,s=81,o=81,t=1)[layout[0]])
    if types in ({'c','s'},{'s','o'}):
        return range(8)
    if types=={'g','c'}:
        return [m for m in range(16) if all(c=='g' or not m>>i&1 for i,c in enumerate(layout))]+[16,17,18]
    return range(2 if sum(types<=set(s) for s in sheets)>1 else 1)


def layouts():
    for alphabet in ('gdptc','cso'):
        for letters in product(alphabet,repeat=4):
            if alphabet=='cso' and set(letters)=={'c'}:
                continue
            s=''.join(letters)
            for v in variants(s):
                yield s,v
