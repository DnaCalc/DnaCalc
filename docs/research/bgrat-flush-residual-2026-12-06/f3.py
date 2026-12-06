"""Flat-top run: which per-row rounding (added or removed store) makes one constant offset fit all 401 rows?"""
import sys, json, struct, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 260
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
d = json.load(open(sys.argv[1] if len(sys.argv) > 1 else 'f2.json'))
out, dbg = run_dbg(d['rows'])
W = 2 * d['K'] + 1
nruns = len(d['rows']) // W
def feats(g):
    lp, z, lnnu, lnb, pw, lb, nu, b, a, lnx = (fd(g[k]) for k in ('logpower', 'z', 'lnnu', 'lnbeta', 'power', 'lnbase', 'nu', 'b', 'a', 'lnx'))
    num = fd(g['num'])
    den, norm, pref, sno, ssum = (mpq(ext(g[k])) for k in ('den', 'norm', 'pref', 'sno', 'ssum'))
    E = mp.exp(-mp.mpf(z)); f = {}
    f['unstore num'] = float((mp.exp(mp.mpf(lp)) - mp.mpf(num)) / mp.mpf(num) * mp.mpf(2) ** 52)
    f['store den'] = -rs(den); f['store norm'] = rs(norm); f['store exp(-z)'] = rs(E); f['store pref'] = rs(pref)
    f['store ssum'] = rs(ssum); f['store sno'] = rs(sno); f['store sno*nu'] = rs(sno * mp.mpf(nu)); f['store sno*nu*nu'] = rs(sno * mp.mpf(nu) ** 2)
    f['store E*num'] = rs(E * mp.mpf(num)); f['store 1/den'] = rs(1 / den)
    f['store exp(lnb)'] = -rs(mp.exp(mp.mpf(lnb))); f['store exp(-lnb)'] = rs(mp.exp(-mp.mpf(lnb)))
    f['store E/den'] = rs(E / den); f['store num/exp(lnb)'] = rs(mp.mpf(num) / mp.exp(mp.mpf(lnb)))
    f['store d1'] = 0.0
    bm = mp.mpf(b)
    cn = mp.mpf(float(mp.mpf(1) / 6))
    f['d1 exact (b-1)/6 instead of stored form'] = float((((bm - 1) / 6) - mp.mpf(float(mp.mpf(float(bm * cn)) - cn))) / ((bm - 1) / 6) * mp.mpf(2) ** 52)
    f['d1 = st((b-1)*cn)'] = float((mp.mpf(float((bm - 1) * cn)) - mp.mpf(float(mp.mpf(float(bm * cn)) - cn))) / ((bm - 1) / 6) * mp.mpf(2) ** 52)
    f['store d1*j1'] = rs(((bm - 1) / 6) * (mp.mpf(z) + bm + 1) * mp.mpf(0.25) / mp.mpf(nu) ** 2)
    f['store pref*d1'] = rs(pref * (bm - 1) / 6)
    return f
for r in range(nruns):
    gs = dbg[r * W:(r + 1) * W]; xl = d['xl'][r * W:(r + 1) * W]
    ms = [float((abs(ext(g['corr'])) - THR) / U) for g in gs]
    xz = [x == '0000000000000000' for x in xl]
    F = [feats(g) for g in gs]
    def gap(vals):
        lo = max([-(m + v) for m, v, z in zip(ms, vals, xz) if not z], default=-1e9); hi = min([-(m + v) for m, v, z in zip(ms, vals, xz) if z], default=1e9)
        return hi - lo, lo, hi
    print('run', r, d['edges'][r][:3], 'baseline gap %.3f' % gap([0.0] * W)[0])
    res = []
    for n in F[0]:
        for s in (1, -1):
            g_, lo, hi = gap([s * f[n] for f in F]); res.append((g_, s, n))
    res.sort(reverse=True)
    for g_, s, n in res[:8]: print('   gap %+.3f  %+d %s' % (g_, s, n))
    names = list(F[0])
    pr = []
    for n1, n2 in itertools.combinations(names, 2):
        for s1 in (1, -1):
            for s2 in (1, -1):
                pr.append((gap([s1 * f[n1] + s2 * f[n2] for f in F])[0], s1, n1, s2, n2))
    pr.sort(reverse=True)
    for p in pr[:5]: print('   pair gap %+.3f  %+d %s  %+d %s' % p)
