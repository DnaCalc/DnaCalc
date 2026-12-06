"""Grouped flush-edge runs: same x with several a (design A) or same nu with several x (design B). BETADIST."""
import ts, eng, random, json, math, struct, time, sys
from fractions import Fraction as Fr
random.seed(int(sys.argv[1])); DES = sys.argv[2]; NG = int(sys.argv[3]); PER = int(sys.argv[4]); OUT = sys.argv[5]
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
pairs = []; group = []
for gi in range(NG):
    if DES == 'A':
        x = random.uniform(0.70, 0.985)
        for j in range(PER):
            z = random.uniform(686.0, 703.0)
            pairs.append((x, z / -math.log(x))); group.append(gi)
    else:
        nu = math.exp(random.uniform(math.log(2000), math.log(40000)))
        for j in range(PER):
            z = random.uniform(686.0, 703.0)
            pairs.append((math.exp(-z / nu), nu + 0.25)); group.append(gi)
grid = [0.012 * 1.2 ** i for i in range(25)]; G = len(grid)
en = eng.eng("BETA.DIST", [(x, a, b, True) for (x, a) in pairs for b in grid])
edges = []
for i, (x, a) in enumerate(pairs):
    pat = [en[i * G + j] != '0000000000000000' for j in range(G)]
    for j in range(G - 1):
        if pat[j] != pat[j + 1]:
            edges.append([x, a, grid[j], grid[j + 1], pat[j], group[i]]); break
for it in range(60):
    mids = [(e[2] + e[3]) / 2 for e in edges]
    res = eng.eng("BETA.DIST", [(e[0], e[1], m, True) for e, m in zip(edges, mids)])
    done = True
    for e, m, r in zip(edges, mids, res):
        if m == e[2] or m == e[3]: continue
        done = False
        if (r != '0000000000000000') == e[4]: e[2] = m
        else: e[3] = m
    if done: break
K = 12
rows = [(e[0], e[1], nxt(e[2], k)) for e in edges for k in range(-K, K + 1)]
t = time.time()
xl = ts.ask("BETADIST", rows, chunk=10000)
print(DES, 'runs', len(edges), 'excel secs %.0f rows %d' % (time.time() - t, len(rows)))
json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'edges': edges, 'K': K}, open(OUT, 'w'))
