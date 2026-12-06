"""Flat-top runs: tune (x, a) so that the maximum over b of the correction sits within a unit of DBL_MIN; then hundreds of
consecutive b near that maximum have the same smooth level and each row compares (stored-log sawtooth + offset) with zero."""
import sys, json, math, struct, random, time
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import ts
from d2 import run_dbg, ext, U, THR
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
def hx(v): return struct.pack('>d', v).hex()
def margins(rows):
    out, dbg = run_dbg([[hx(v) for v in r] for r in rows])
    assert len(dbg) == len(rows), (len(dbg), len(rows))
    return [float((abs(ext(g['corr'])) - THR) / U) for g in dbg]
random.seed(int(sys.argv[1])); NX = int(sys.argv[2]); OUT = sys.argv[3]
xs = [random.uniform(0.72, 0.975) for i in range(NX)]
grid = [0.78 + 0.004 * i for i in range(40)]
sel = []
for x in xs:
    lo, hi = 650.0 / -math.log(x), 720.0 / -math.log(x)        # a range: large a -> smaller correction
    for it in range(60):
        a = (lo + hi) / 2
        try: m = max(margins([(x, a, b) for b in grid]))
        except AssertionError: m = -1e9                           # arm not reached / total flush: treat as too small
        if m > 0: lo = a
        else: hi = a
        if hi - lo <= 4 * math.ulp(a): break
    a0 = lo
    fine = [0.80 + 0.0005 * i for i in range(260)]
    try: ms = margins([(x, a0, b) for b in fine])
    except AssertionError: continue
    k = max(range(len(ms)), key=lambda i: ms[i])
    if k < 3 or k > len(fine) - 4: continue
    bmax = fine[k]
    # fine tuning with ulps of x and a: mean margin over 6 consecutive b at the top
    cands = []
    rows = []; idx = []
    for i in range(-20, 21):
        for j in range(-20, 21):
            xi, aj = nxt(x, i), nxt(a0, j)
            for t in range(6):
                rows.append((xi, aj, nxt(bmax, 7 * t))); idx.append((i, j))
    try: ms = margins(rows)
    except AssertionError: continue
    acc = {}
    for (i, j), m in zip(idx, ms): acc.setdefault((i, j), []).append(m)
    best = sorted(acc.items(), key=lambda kv: abs(sum(kv[1]) / len(kv[1])))[:3]
    for (i, j), v in best:
        if abs(sum(v) / len(v)) < 2.5: sel.append((nxt(x, i), nxt(a0, j), bmax, sum(v) / len(v)))
    print('x=%.5f a0=%.3f bmax=%.4f best mean margins %s' % (x, a0, bmax, ['%.2f' % (sum(v) / len(v)) for _, v in best])); sys.stdout.flush()
print('selected runs', len(sel))
K = 200
rows = [(x, a, nxt(b, k)) for x, a, b, m in sel for k in range(-K, K + 1)]
xl = []
for i in range(0, len(rows), 2000):
    xl += ts.ask("BETADIST", rows[i:i + 2000], timeout=200)
json.dump({'rows': [[hx(v) for v in r] for r in rows], 'xl': xl, 'edges': [list(s) for s in sel], 'K': K}, open(OUT, 'w'))
print('asked', len(rows))
