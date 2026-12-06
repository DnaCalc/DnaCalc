"""Collect many flush-edge runs (25 consecutive b each) for the residual regression. Output d4.json."""
import ts, eng, random, json, math, struct, time, sys
random.seed(int(sys.argv[1]) if len(sys.argv) > 1 else 5151)
NP = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
OUT = sys.argv[3] if len(sys.argv) > 3 else 'd4.json'
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
pairs = []
for i in range(NP):
    x = random.uniform(0.70, 0.985)
    z = random.uniform(684.0, 703.0)
    pairs.append((x, z / -math.log(x)))
grid = [0.012 * 1.2 ** i for i in range(25)]            # 0.012 .. 0.95
rows = [(x, a, b, True) for (x, a) in pairs for b in grid]
en = eng.eng("BETA.DIST", rows)
G = len(grid)
edges = []
for i, (x, a) in enumerate(pairs):
    pat = [en[i * G + j] != '0000000000000000' for j in range(G)]
    for j in range(G - 1):
        if pat[j] != pat[j + 1]:
            edges.append([x, a, grid[j], grid[j + 1], pat[j]]); break
print('edges', len(edges), 'of', len(pairs)); sys.stdout.flush()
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
rows = [(e[0], e[1], nxt(e[2], k), True) for e in edges for k in range(-K, K + 1)]
t = time.time()
xl = ts.ask("BETA.DIST", rows)
print('excel secs %.0f rows %d' % (time.time() - t, len(rows)))
en = eng.eng("BETA.DIST", rows)
json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'eng': en, 'edges': edges, 'K': K}, open(OUT, 'w'))
print('differ', sum(1 for a_, b_ in zip(xl, en) if a_ != b_), 'of', len(rows))
