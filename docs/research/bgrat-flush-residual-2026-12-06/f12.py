"""Flat-top runs: the correction in TOMS 708's normalisation, U = r exp(-u), u = algdiv(b, a) + b ln(nu), as a second model."""
import sys, json, struct, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 320
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
def st(v): return mp.mpf(float(v))
UU = mpq(U); TH = mpq(THR)
variants = {}
def model(g, rst, w1st, w2mode, ust, lzst):
    a, b, nu, lnx, z = (mp.mpf(fd(g[k])) for k in ('a', 'b', 'nu', 'lnx', 'z'))
    sno = mpq(ext(g['sno']))
    lz = st(mp.log(z)) if lzst else mp.log(z)
    gl = st(mp.loggamma(b))
    r = mp.exp(b * lz - z - gl)
    if rst: r = st(r)
    w1 = mp.loggamma(a) - mp.loggamma(a + b)            # algdiv(b, a)
    if w1st: w1 = st(w1)
    lnnu = st(mp.log(nu))
    w2 = b * lnnu
    if w2mode == 1: w2 = st(w2)
    e = w1 + w2
    if w2mode == 2: e = st(st(w2) + w1)
    Uv = r * mp.exp(-e)
    if ust: Uv = st(Uv)
    return float((abs(Uv * sno) - TH) / UU)
runs = []
for fn in sys.argv[1:]:
    d = json.load(open(fn)); out, dbg = run_dbg(d['rows']); W = 2 * d['K'] + 1
    for r in range(len(d['rows']) // W):
        gs = dbg[r * W:(r + 1) * W]; xz = [x == '0000000000000000' for x in d['xl'][r * W:(r + 1) * W]]
        if all(xz) or not any(xz): continue
        runs.append((gs, xz, [float((abs(ext(g['corr'])) - THR) / U) for g in gs]))
def gap(ms, xz):
    lo = max([-m for m, z in zip(ms, xz) if not z], default=-1e9); hi = min([-m for m, z in zip(ms, xz) if z], default=1e9)
    return hi - lo
base = [gap(ms, xz) for gs, xz, ms in runs]
print('runs', len(runs), 'present model: mean crossing %.3f, consistent %d' % (-sum(base) / len(base), sum(g > 0 for g in base)))
for rst, w1st, w2mode, ust, lzst in itertools.product((1, 0), (1, 0), (0, 1, 2), (0, 1), (1, 0)):
    gs_ = [gap([model(g, rst, w1st, w2mode, ust, lzst) for g in gs], xz) for gs, xz, ms in runs[:8]]
    print('r %s, algdiv %s, b ln nu %s, U %s, ln z %s: mean crossing %.2f on 8 runs, consistent %d' % ('stored' if rst else 'ext', 'stored' if w1st else 'exact', ['ext', 'stored', 'sum stored'][w2mode], 'stored' if ust else 'ext', 'stored' if lzst else 'exact', -sum(gs_) / len(gs_), sum(g > 0 for g in gs_)))
    sys.stdout.flush()
