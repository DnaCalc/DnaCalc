"""All flat-top runs: baseline gap per run, and for each single candidate how many runs it makes consistent."""
import sys, json, struct, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 300
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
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
      'power = lb + st(b*lb)': float((lb + mp.mpf(float(b * lb)) - lp) * T), 'power = st(lb + st(b*lb))': float((mp.mpf(float(lb + mp.mpf(float(b * lb)))) - lp) * T),
      'power = (b+1)*ln(xi) exact': float(((b + 1) * mp.log(-lnx) - lp) * T),
      'store (b-1)': 0.0, 'store b*(b+1)': 0.0,
      'store 1-b then /6': float((mp.mpf(float(mp.mpf(float(1 - b)) / 6)) + d1m) / d1x * T * -1),
      'store pref then *ssum stored': rs(pref) + rs(ssum),
      'lnbeta rounding as if exact sum of true parts': 0.0,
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
for r in res[:10]: print('  %2d  %+.3f  %+d %s' % r)
top = [(s_, n) for c, mg, s_, n in res if n not in ('store exp(-z)', 'store exp(lnnu)', 'lnnu exact', 'lnnu times b', 'store (b-1)', 'store b*(b+1)', 'lnbeta rounding as if exact sum of true parts')][:14]
pr = []
for (s1, n1), (s2, n2) in itertools.combinations(top, 2):
    if n1 == n2: continue
    gs = [gap(ms, xz, [s1 * f[n1] + s2 * f[n2] for f in F]) for ms, xz, F, e in runs]
    pr.append((sum(g > 0 for g in gs), sum(gs) / len(gs), s1, n1, s2, n2))
pr.sort(reverse=True)
print('pairs:')
for p in pr[:6]: print('  %2d  %+.3f  %+d %s | %+d %s' % p)
