"""Plan the seed-42 art review map. Only terrain and edges enter the simulation."""
from collections import defaultdict
from junctions import layouts, variants
from math import sin, cos, hypot
from pathlib import Path
from random import Random

rng = Random(42)
W, H = 120, 240
MASK = (1 << 64) - 1
cells = [(x, y) for y in range(H) for x in range(y % 2, W*2, 2)]
grid, edges, fixed = {}, defaultdict(int), set()


def rank(p, n, salt=0x1d9d3):
    # Predict the painter's initial choice to find suitable sites. The
    # renderer still chooses all cells, including its own repeat repairs.
    x, y = p
    z = 42 ^ (((y*W+x//2)*0x9e3779b97f4a7c15) & MASK) ^ salt
    z = ((z ^ (z >> 30))*0xbf58476d1ce4e5b9) & MASK
    z = ((z ^ (z >> 27))*0x94d049bb133111eb) & MASK
    return (z ^ (z >> 31)) % n


def diag(x, y):
    return ((x-1,y-1), (x+1,y-1), (x-1,y+1), (x+1,y+1))


def corners(x, y):
    return ((x,y-2), (x+1,y-1), (x,y), (x-1,y-1))


def link(x,y,a,b):
    u,v = (x+a)//2, (y+b)//2
    if (x-a)*(y-b) < 0:
        return (3*u-v)%7 and (u+2*v)%5 and (7*u+v)%11
    return (3*u-v)%5 and (u-2*v)%5


def wave(x,y):
    return sin(x*.15+y*.09)+.75*cos(y*.21-x*.07)+.5*sin(x*.35-y*.27)+.25*cos(x*.87+y*.6)


# Three main continents and two archipelagos, with a wide shelf for the
# many shallow and deep water variants. Distances use staggered coordinates.
islands = [(60,74,45,59),(70,148,34,46),(49,201,27,20),
           (168,66,46,47),(185,121,34,32),(155,183,54,40),
           (115,116,10,14),(114,27,10,12),(116,63,8,14),
           (19,148,8,16),(222,182,8,15),(96,211,9,10)]
for x,y in cells:
    a = wave(x,y)
    b = wave(y+26,x+31)
    d = min((hypot((x-u)/w,(y-v)/h)-1)*min(w,h) for u,v,w,h in islands) + 3*a + b
    if d > 13 or y < 5 or y > 234:
        t = 'o'
    elif d > 4:
        t = 's'
    elif d > 0:
        t = 'c'
    elif min(y,H-y) < 42 + 6*b:
        t = 'n' if a < -.25 else 't'
    elif x > 118 and 57+b*5 < y < 124+a*7:
        t = 'd' if b < .75 else 'p'
    elif y < 67+a*5 or y > 175+4*a or (x < 90 and 89+b*6 < y < 119):
        t = 'b' if b < -.1 else 'p'
    elif 125 < y < 178 and a < -.1:
        t = 'j' if b < .95 else 'w'
    else:
        t = 'f' if b < -.35 else ('a' if a > 2.45 else 'g')
    if t not in 'osc' and abs(a+.3*b) < .44 and rng.random() < .79:
        t = 'h' if abs(a+.3*b) > .21 else 'm'
    grid[x,y] = t

# Select sites with the required edges, preferring existing habitat.
sites = [p for p in cells if 5<p[0]<234 and 10<p[1]<230]
rng.shuffle(sites)
interior = [p for p in sites if all(grid[q] not in 'cos' for q in (*diag(*p),p))]
links = {p:sum(1<<i for i,q in enumerate(diag(*p)) if link(*p,*q)) for p in interior}


def place(group, soil, mask, center):
    def cost(p):
        x,y=p
        wrong = sum(grid[q] not in soil for q in (*diag(*p),p))
        return hypot(x-center[0],y-center[1])+wrong*3 + rank(p,13)
    candidates = (p for p in interior if links[p]&mask==mask and p not in fixed
                  and (group!='m' or 61<=p[1]<=179)
                  and not fixed.intersection(diag(*p)))
    p = min(candidates,key=cost)
    grid[p] = group
    fixed.add(p)
    for j,q in enumerate(diag(*p)):
        if group.isupper():
            t = group if mask>>j&1 else group.lower()
        else:
            t = ('i' if group in 'iz' else 'h' if j%2 else 'm') if mask>>j&1 else soil[0]
        grid[q]=t
        fixed.add(q)


ranges = [('m','g',(66,84)), ('i','t',(56,39)), ('v','g',(165,145)),
          ('z','t',(155,206)), ('h','g',(173,54)),
          ('h','f',(46,67)), ('m','f',(42,85)), ('v','f',(191,126)),
          ('h','j',(82,151)), ('m','j',(60,157)), ('v','j',(143,167)),
          ('G','g',(82,127)), ('P','p',(70,106)), ('D','d',(163,86)), ('T','t',(171,33))]
for mask in sorted(range(16),key=int.bit_count,reverse=True):
    for group,soil,center in ranges:
        if mask==15 and soil in 'fj':
            continue
        place(group,soil,mask,center)

# River junctions use N,E,S,W banks. Store each segment on both banks.
arms = [(0,3,5),(0,1,3),(3,2,3),(2,1,1)]
def river(p,mask,flood=False):
    bank = corners(*p)
    for bit,(a,b,d) in enumerate(arms):
        if mask>>bit&1:
            for q,side in [(bank[a],d),(bank[b],d^4)]:
                edges[q] |= 1<<side
                if flood and grid[q] not in 'cos':
                    grid[q]='r'
    fixed.update(bank)

sample={}
for flood in (True, False):
    for mask in range(15,0,-1):
        for basin in range(1 if flood else 3):
            center = (178,85) if flood else [(55,122),(179,161),(53,67)][basin]
            p=min((p for p in interior if not fixed.intersection(corners(*p))
                   and all(grid[q] not in 'cos' for q in corners(*p))
                   and all(hypot(p[0]-a,p[1]-b)>6 for a,b in sample)),
                  key=lambda p:hypot(p[0]-center[0],p[1]-center[1])+rank(p,38))
            for q in corners(*p):
                grid[q]='d' if flood else 'g'
            river(p,mask,flood)
            sample[p]=(mask,flood)
for m,water in [(3,1),(3,3),(12,1),(12,3)]:
    p=next(p for p in sites if not fixed.intersection(corners(*p))
           and all((grid[q]=='c' if i==water else grid[q] not in 'cos') for i,q in enumerate(corners(*p))))
    river(p,m)
    sample[p]=(m,False)


# Continue the sample arms along the drainage gradient. Confluences can
# meet existing channels, but never change a reserved junction's arm mask.
def extend(p, bit, flood):
    dx,dy = ((-1,-1),(1,-1),(-1,1),(1,1))[bit]
    x,y = p
    for step in range(rng.randrange(4,13)):
        x,y=x+dx,y+dy
        if (x,y) in network:
            return
        network.add((x,y))
        bank=corners(x,y)
        if any(grid[q] in 'cos' for q in bank):
            return
        options=[(dx,dy),(-dx,dy),(dx,-dy)]
        if rng.random()<.65:
            options[0],options[1]=options[1],options[0]
        for a,b in options:
            if (x+a,y+b) in sample:
                continue
            arm=(a>0)+2*(b>0)
            u,v,_=arms[arm]
            pair=[bank[u],bank[v]]
            if any(grid[q] in 'vzim' or grid[q].isupper() for q in pair):
                continue
            if flood and any(grid[q] not in 'rdp' for q in pair):
                continue
            river((x,y),1<<arm,flood)
            dx,dy=a,b
            break
        else:
            return

network=set(sample)
for p,(mask,flood) in sample.items():
    for bit in range(4):
        if mask>>bit&1:
            extend(p,bit,flood)


# At cold latitudes all three soils can carry pines. A few warmer
# grassland and plains pockets interrupt the tundra forest.
for p in sites:
    if p not in fixed and min(p[1],H-p[1]) < 39 and grid[p] in 'nt' and wave(p[0]+80,p[1])>.15:
        grid[p]='f' if wave(p[1],p[0])<.4 else 'b'

base = dict(zip('abfnjwhmvizr','gpgtgggggttd'))
def soil(q):
    code = grid[q].lower()
    return base.get(code,code)


def beach(p,layout):
    around=corners(*p)
    touch=[i for i,t in enumerate(layout) if t=='g' and 'c' in (layout[i-1],layout[(i+1)%4])]
    wide=sum(1<<i for i in touch if rank(around[i],100,0x6265616368)<28)
    inland=[i for i,t in enumerate(layout) if t=='g' and i not in touch]
    n=1<<len(inland)
    r=rank(p,n if wide else n+3)
    return 16+r-n if r>=n else wide+sum(((r>>j)&1)<<i for j,i in enumerate(inland))


def shore_buffer(p):
    x,y=p
    return [(x+i,y-1+j) for i in range(-3,4) for j in range(-3,4)
            if (i+j)%2 and abs(i)+abs(j)<=3]


def transitions():
    # Reserve whole junctions, preferably where the original coast or soil
    # already matches. Keep unusual four-soil blends together in the foothills.
    available=[p for p in sites if not fixed.intersection(corners(*p))]
    native={p:''.join(map(soil,corners(*p))) for p in available}
    waters=[p for p in available if set(native[p])<=set('cso')]
    sea=[p for p in waters if 's' in native[p]]
    shore=[p for p in available if 'c' in native[p] and not set(native[p])&set('os')]
    green=[p for p in available if all(soil(q) in 'gc' and q not in fixed for q in shore_buffer(p))]
    dry=[p for p in available if not set(native[p])&set('cos')]
    def choose(layout,v):
        types=set(layout)
        water=types<=set('cso')
        beach_type=types=={'g','c'}
        if beach_type:
            candidates=green
        elif water:
            candidates=sea
        elif 'c' in types:
            candidates=shore
        else:
            candidates=dry
        n=len(variants(layout))
        best=None
        score=1000
        for p in candidates:
            if (beach(p,layout) if beach_type else rank(p,n))!=v:
                continue
            around=corners(*p)
            if fixed.intersection(around):
                continue
            diff=sum(a!=b for a,b in zip(native[p],layout))
            if beach_type and any(soil(q) not in 'gc' for q in shore_buffer(p)):
                continue
            if 'c' in types and not water and not beach_type:
                diff+=sum(a in 'gc' and a!=b for a,b in zip(native[p],layout))
            if not water and 't' in types:
                diff+=min(p[1],H-p[1])/60
            if diff<score:
                best,score=p,diff
                if diff==0:
                    break
        assert best,(layout,v)
        return best
    tasks=[(s,v) for s,v in layouts() if len(set(s))>1]
    rng.shuffle(tasks)
    tasks.sort(key=lambda pair: set(pair[0])!={'g','c'})
    for layout,v in tasks:
        p=choose(layout,v)
        for q,t in zip(corners(*p),layout):
            grid[q]=t
            fixed.add(q)
        if set(layout)=={'g','c'}:
            fixed.update(shore_buffer(p))

if __name__=='__main__':
    transitions()
    # Scatter a few bonus grasslands to show all three TNT yield variants.
    for p in [q for q in sites if grid[q]=='g' and q not in fixed][:18]:
        grid[p]='a'
    out = Path('shots/showcase')
    out.mkdir(parents=True,exist_ok=True)
    (out/'world.map').write_text(''.join(f'{grid[p]}{edges[p]:02x}'+ ('\n' if p[0]//2==W-1 else ' ') for p in cells))

    (out/'yields.map').write_bytes((out/'world.map').read_bytes())
