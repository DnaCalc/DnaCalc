"""Flush-edge runs in b for the direct bgrat arm: engine edge by bisection, then 41 consecutive b asked of Excel."""
import ts, eng, random, json, math, struct, time
from collections import Counter
random.seed(991)
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
pairs = []
while len(pairs) < 150:
    x = random.choice([0.72, 0.75, 0.9, 0.97]) if random.random() < 0.3 else random.uniform(0.70, 0.985)
    z = random.uniform(686.0, 703.0)
    a = z / -math.log(x)
    pairs.append((x, a))
grid = [0.03 + 0.02 * i for i in range(48)]
rows = [(x, a, b, True) for (x, a) in pairs for b in grid]
en = eng.eng("BETA.DIST", rows)
edges = []
for i, (x, a) in enumerate(pairs):
    pat = [en[i * 48 + j] != '0000000000000000' for j in range(48)]
    for j in range(47):
        if pat[j] != pat[j + 1]:
            edges.append([x, a, grid[j], grid[j + 1], pat[j]])
            break
print('pairs with an engine edge in b:', len(edges), 'of', len(pairs))
# bisect to adjacent doubles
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
runs = []
for e in edges:
    bs = [nxt(e[2], k) for k in range(-20, 21)]
    runs.append((e, bs))
rows = [(e[0], e[1], b, True) for e, bs in runs for b in bs]
t = time.time()
xl = ts.ask("BETA.DIST", rows)
print('excel secs %.0f' % (time.time() - t))
en = eng.eng("BETA.DIST", rows)
json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'eng': en, 'edges': edges}, open('d1.json', 'w'))
bad = 0; badruns = 0; kinds = Counter()
for i, (e, bs) in enumerate(runs):
    m = [(xl[i * 41 + k], en[i * 41 + k]) for k in range(41)]
    nb = sum(1 for a_, b_ in m if a_ != b_)
    fl = sum(1 for a_, b_ in m if (a_ == '0000000000000000') != (b_ == '0000000000000000'))
    bad += nb; badruns += nb > 0
    kinds[(nb, fl)] += 1
print('rows', len(rows), 'differ', bad, 'runs with a difference', badruns, 'of', len(runs))
print('(differing rows, of which zero/nonzero flips) per run:', sorted(kinds.items()))
