"""Flush-edge runs with nu = a + (b-1)/2 an exact power of two: does the residual shrink?  Asked through BETADIST."""
import ts, eng, random, json, math, struct, time, sys
from fractions import Fraction as Fr
random.seed(int(sys.argv[1])); NP = int(sys.argv[2]); OUT = sys.argv[3]; MODE = sys.argv[4]   # MODE pow2 | generic
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
def nu_of(a, b):
    bm1 = float(Fr(b) - 1)                      # one store of the exact difference (b >= 2^-11 here)
    return float(Fr(a) + Fr(bm1) / 2)           # x87 add: exact in 64 bits here, one rounding
def edge_for(pairs):
    grid = [0.012 * 1.2 ** i for i in range(25)]; G = len(grid)
    en = eng.eng("BETA.DIST", [(x, a, b, True) for (x, a) in pairs for b in grid])
    edges = []
    for i, (x, a) in enumerate(pairs):
        pat = [en[i * G + j] != '0000000000000000' for j in range(G)]
        e = None
        for j in range(G - 1):
            if pat[j] != pat[j + 1]:
                e = [x, a, grid[j], grid[j + 1], pat[j]]; break
        edges.append(e)
    live = [e for e in edges if e]
    for it in range(60):
        mids = [(e[2] + e[3]) / 2 for e in live]
        res = eng.eng("BETA.DIST", [(e[0], e[1], m, True) for e, m in zip(live, mids)])
        done = True
        for e, m, r in zip(live, mids, res):
            if m == e[2] or m == e[3]: continue
            done = False
            if (r != '0000000000000000') == e[4]: e[2] = m
            else: e[3] = m
        if done: break
    return edges
cand = []
for i in range(NP):
    k = random.choice([11, 12, 13, 14, 15])
    z = random.uniform(686.0, 703.0)
    nu = 2.0 ** k if MODE == 'pow2' else 2.0 ** k * random.uniform(1.0, 1.9)
    x = math.exp(-z / nu)
    cand.append([x, nu, nu + 0.25])              # a guess for b = 0.5
pairs = [(c[0], c[2]) for c in cand]
for rnd in range(4 if MODE == 'pow2' else 1):
    edges = edge_for(pairs)
    if MODE != 'pow2': break
    newpairs = []
    for c, e in zip(cand, edges):
        if e is None: newpairs.append((c[0], c[2])); continue
        c[2] = float(Fr(c[1]) + Fr(1, 2) - Fr(e[2]) / 2)
        newpairs.append((c[0], c[2]))
    pairs = newpairs
edges = edge_for(pairs)
K = 12; runs = []
for c, e in zip(cand, edges):
    if e is None: continue
    bs = [nxt(e[2], k) for k in range(-K, K + 1)]
    if MODE == 'pow2' and any(nu_of(e[1], b) != c[1] for b in bs): continue
    runs.append((e, bs))
print(MODE, 'runs', len(runs), 'of', NP); sys.stdout.flush()
rows = [(e[0], e[1], b) for e, bs in runs for b in bs]
t = time.time()
xl = ts.ask("BETADIST", rows)
print('excel secs %.0f rows %d' % (time.time() - t, len(rows)))
json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'edges': [e for e, bs in runs], 'K': K}, open(OUT, 'w'))
