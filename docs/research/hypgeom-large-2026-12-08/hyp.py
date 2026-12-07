"""Answer 10 E11 and large-population HYPGEOM.DIST cumulative (pt9a, dc-6332.13)."""
import sys, json, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
rows, labs = [], []
def add(lab, r): rows.append(r); labs.append(lab)
for m in (range(6, 31, 2) if len(sys.argv) < 3 else []):
    N = 2**m; K = 3 * N // 8
    add('E11-3/8', [1, 1, K, N, False]); add('E11-5/8', [0, 1, K, N, False]); add('E11-5/8c', [0, 1, K, N, True])
    for n in [2, 8, 31]:
        add('E11-short', [1, n, K, N, False]); add('E11-short-c', [1, n, K, N, True])
for N in ([2**m + 1 for m in range(6, 31, 4)] if len(sys.argv) < 3 else []):
    K = 3 * N // 8; add('E11-odd', [1, 1, K, N, False]); add('E11-odd', [2, 8, K, N, True])
# large-population cumulative around and away from the mode (the bounded route above 131072 terms)
for N in [int(v) for v in sys.argv[1].split(',')] if len(sys.argv) > 1 and sys.argv[1] else []:
    n = N // 2; K = N // 2; mode = n * K // N
    for off in [-4000, -400, -40, -4, 0, 4, 40, 400, 4000]:
        add('large-c', [mode + off, n, K, N, True])
    n = N // 10; K = N // 3; mode = n * K // N
    for off in [-2000, -200, 0, 200, 2000]:
        add('large-c2', [mode + off, n, K, N, True])
import time
t = time.time(); xl, p = ts.ask('HYPGEOM.DIST', rows, timeout=1800); print('excel', time.time() - t, set(ts.builds(p)))
t = time.time(); en = eng.eng('HYPGEOM.DIST', rows); print('engine', time.time() - t)
c = collections.Counter(); d = collections.Counter()
diffs = []
for l, r, a, b in zip(labs, rows, xl, en):
    c[l] += 1
    if a != b:
        d[l] += 1
        try: u = int(a, 16) - int(b, 16)
        except: u = None
        diffs.append((l, r, a, b, u))
for l in c: print(l, c[l], 'differ', d[l])
for x in diffs[:40]: print(x)
json.dump(dict(labels=labs, rows=rows, excel=xl, engine=en), open('w/hyp-%s.json' % (sys.argv[1] if len(sys.argv) > 1 else 'e11'), 'w'))
