"""Flat-top runs, second tuner: bisect a on the engine's own zero/non-zero answer at the top, then scan ulps of x and a."""
import sys, json, math, struct, random, time
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import ts, eng
from d2 import run_dbg, ext, U, THR
eng.BIN = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_dbg.bin'
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
def hx(v): return struct.pack('>d', v).hex()
def margins(rows):
    out, dbg = run_dbg([[hx(v) for v in r] for r in rows])
    if len(dbg) != len(rows): return None
    return [float((abs(ext(g['corr'])) - THR) / U) for g in dbg]
def nonzero(rows):
    return [v != '0000000000000000' for v in eng.eng("BETA.DIST", [r + (True,) for r in rows], env={'FBL5_DBG_OFF': '1'})]
random.seed(int(sys.argv[1])); NX = int(sys.argv[2]); OUT = sys.argv[3]
xs = [random.uniform(0.72, 0.975) for i in range(NX)]
lo = {x: 600.0 / -math.log(x) for x in xs}; hi = {x: 730.0 / -math.log(x) for x in xs}
bm = {x: 0.864 for x in xs}
for rnd in range(2):
    for it in range(70):
        mid = {x: (lo[x] + hi[x]) / 2 for x in xs}
        nz = nonzero([(x, mid[x], bm[x]) for x in xs])
        for x, v in zip(xs, nz):
            if v: lo[x] = mid[x]
            else: hi[x] = mid[x]
    if rnd == 0:
        for x in xs:
            fine = [0.84 + 0.0005 * i for i in range(100)]
            ms = margins([(x, lo[x], b) for b in fine])
            if ms is None: continue
            k = max(range(len(ms)), key=lambda i: ms[i]); bm[x] = fine[k]
            lo[x] *= 0.999; hi[x] = lo[x] * 1.002
sel = []
for x in xs:
    a0 = lo[x]; rows = []; idx = []
    for i in range(-30, 31):
        for j in range(-30, 31):
            for t in range(4):
                rows.append((nxt(x, i), nxt(a0, j), nxt(bm[x], 11 * t))); idx.append((i, j))
    ms = margins(rows)
    if ms is None: continue
    acc = {}
    for ij, m in zip(idx, ms): acc.setdefault(ij, []).append(m)
    best = sorted(acc.items(), key=lambda kv: abs(sum(kv[1]) / len(kv[1])))[:2]
    for (i, j), v in best:
        if abs(sum(v) / len(v)) < 3.0: sel.append((nxt(x, i), nxt(a0, j), bm[x], sum(v) / len(v)))
    print('x=%.5f a0=%.3f bmax=%.4f best %s' % (x, a0, bm[x], ['%.1f' % (sum(v) / len(v)) for _, v in best])); sys.stdout.flush()
print('selected runs', len(sel))
K = 200
rows = [(x, a, nxt(b, k)) for x, a, b, m in sel for k in range(-K, K + 1)]
xl = []
for i in range(0, len(rows), 2000):
    xl += ts.ask("BETADIST", rows[i:i + 2000], timeout=200)
json.dump({'rows': [[hx(v) for v in r] for r in rows], 'xl': xl, 'edges': [list(s) for s in sel], 'K': K}, open(OUT, 'w'))
print('asked', len(rows))
