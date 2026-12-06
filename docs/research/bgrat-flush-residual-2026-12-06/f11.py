"""All flat-top runs: baseline gap per run, and for each single candidate how many runs it makes consistent."""
import sys, json, struct, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 300
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
import math
def lastfree(a, b, lnb):
    # ln B = s5 - blp with blp = st(a * ln(1 + st(b/a))); s5 is the double with RN53(s5 - blp) = lnb
    h = mp.mpf(float(b / a)); blp = mp.mpf(float(a * mp.log(1 + h)))
    u = mp.mpf(math.ulp(float(lnb + blp)))
    base = mp.mpf(float(lnb + blp))
    for k in (0, 1, -1, 2, -2):
        s5 = base + k * u
        if mp.mpf(float(s5 - blp)) == lnb: return float(-((s5 - blp) - lnb) * T)
    return 0.0
def lasttwo(a, b, lnb):
    # also keep the step before (minus b * LN(a + b)) unrounded: s4 - st(b*LN(ab)) - blp
    h = mp.mpf(float(b / a)); blp = mp.mpf(float(a * mp.log(1 + h)))
    ab = mp.mpf(float(a + b)); t = mp.mpf(float(b * mp.mpf(float(mp.log(ab)))))
    u = mp.mpf(math.ulp(float(lnb + blp)))
    base = mp.mpf(float(lnb + blp))
    for k in (0, 1, -1, 2, -2):
        s5 = base + k * u
        if mp.mpf(float(s5 - blp)) != lnb: continue
        u4 = mp.mpf(math.ulp(float(s5 + t))); b4 = mp.mpf(float(s5 + t))
        for k4 in (0, 1, -1, 2, -2):
            s4 = b4 + k4 * u4
            if mp.mpf(float(s4 - t)) == s5: return float(-((s4 - t - blp) - lnb) * T)
    return 0.0
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
T = mp.mpf(2) ** 52
def feats(g):
    a, b, nu, lnx, z, lp, lb, lnnu, lnb, pw = (mp.mpf(fd(g[k])) for k in ('a', 'b', 'nu', 'lnx', 'z', 'logpower', 'lnbase', 'lnnu', 'lnbeta', 'power'))
    num = mp.mpf(fd(g['num'])); den, norm, pref, sno, ssum = (mpq(ext(g[k])) for k in ('den', 'norm', 'pref', 'sno', 'ssum'))
    cn = mp.mpf(float(mp.mpf(1) / 6)); bcn = mp.mpf(float(b * cn)); d1m = mp.mpf(float(bcn - cn)); d1x = (b - 1) / 6
    E = mp.exp(-z)
    return {
      'd1 exact': float((d1x - d1m) / d1x * T), 'd1 = st((b-1)*cn)': float((mp.mpf(float((b - 1) * cn)) - d1m) / d1x * T),
      'd1 = (b-1)*cn unrounded': float(((b - 1) * cn - d1m) / d1x * T), 'd1 = st((b-1)/6)': float((mp.mpf(float(d1x)) - d1m) / d1x * T),
      'unstore num': float((mp.exp(lp) - num) / num * T), 'unstore logpower': float((pw * lb - lp) * T),
      'store den': -rs(den), 'store norm': rs(norm), 'store exp(-z)': rs(E), 'store pref': rs(pref), 'store ssum': rs(ssum), 'store sno': rs(sno),
      'store exp(lnb)': -rs(mp.exp(lnb)), 'store exp(-lnb)': rs(mp.exp(-lnb)), 'store exp(lnnu)': -rs(mp.exp(lnnu)),
      'lnnu times b': float((1 - b) * (lnnu - mp.log(nu)) * T), 'lnnu exact': float((lnnu - mp.log(nu)) * T),
      'lnbeta exact': float((lnb - mp.log(mp.beta(a, b))) * T), 'store d1*j1': rs(d1x * (z + b + 1) * mp.mpf(0.25) / nu ** 2),
      'W lnB last step unstored': lastfree(a, b, lnb),
      'W lnB last two steps unstored': lasttwo(a, b, lnb),
    }
runs = []
for fn in sys.argv[1:]:
    d = json.load(open(fn)); out, dbg = run_dbg(d['rows']); W = 2 * d['K'] + 1
    if len(dbg) != len(d['rows']): print(fn, 'dbg mismatch'); continue
    for r in range(len(d['rows']) // W):
        gs = dbg[r * W:(r + 1) * W]; xl = d['xl'][r * W:(r + 1) * W]
        ms = [float((abs(ext(g['corr'])) - THR) / U) for g in gs]; xz = [x == '0000000000000000' for x in xl]
        if all(xz) or not any(xz): continue
        runs.append((ms, xz, [feats(g) for g in gs], d['edges'][r]))
def gap(ms, xz, vals):
    lo = max([-(m + v) for m, v, z in zip(ms, vals, xz) if not z], default=-1e9); hi = min([-(m + v) for m, v, z in zip(ms, vals, xz) if z], default=1e9)
    return hi - lo
base = [gap(ms, xz, [0.0] * len(ms)) for ms, xz, F, e in runs]
print('flat-top runs', len(runs), '; consistent with one constant offset:', sum(g > 0 for g in base), '; gaps', ' '.join('%.2f' % g for g in sorted(base)))
names = list(runs[0][2][0])
res = []
for n in names:
    for s in (1, -1):
        gs = [gap(ms, xz, [s * f[n] for f in F]) for ms, xz, F, e in runs]
        res.append((sum(g > 0 for g in gs), sum(gs) / len(gs), s, n))
res.sort(reverse=True)
print('candidate: runs made consistent, mean gap (baseline mean %.3f)' % (sum(base) / len(base)))
for r in res: 
    if r[3].startswith('W'): print('  %2d  %+.3f  %+d %s' % r)
