"""Single-rounding hypotheses on the 873 flush-edge runs (d4.json): which added or removed binary64 store moves the
engine's correction toward Excel's flush pattern. Units: relative 2^-52 (one unit of 2^-1074 at DBL_MIN)."""
import json, sys, struct, itertools, pickle, os
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from fractions import Fraction as Fr
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 240
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
def rel_store(v):
    """relative change (in units of 2^-52) from storing mp value v to binary64"""
    return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
d = json.load(open('d4.json'))
if os.path.exists('d5-cache.pkl'):
    feats, margin = pickle.load(open('d5-cache.pkl', 'rb'))
else:
    out, dbg = run_dbg(d['rows'])
    feats = []; margin = []
    for g in dbg:
        lp, z, lnnu, lnb, pw, lb, nu = (fd(g[k]) for k in ('logpower', 'z', 'lnnu', 'lnbeta', 'power', 'lnbase', 'nu'))
        num = fd(g['num'])
        den, norm, pref, sno, ssum, corr = (mpq(ext(g[k])) for k in ('den', 'norm', 'pref', 'sno', 'ssum', 'corr'))
        E = mp.exp(-mp.mpf(z))
        f = {}
        f['unstore num'] = float((mp.exp(mp.mpf(lp)) - mp.mpf(num)) / mp.mpf(num) * mp.mpf(2) ** 52)
        f['store den'] = -rel_store(den)
        f['store norm'] = rel_store(norm)
        f['store exp(-z)'] = rel_store(E)
        f['store pref'] = rel_store(pref)
        f['store ssum'] = rel_store(ssum)
        f['store sno'] = rel_store(sno)
        f['store sno*nu'] = rel_store(sno * mp.mpf(nu))
        f['store sno*nu*nu'] = rel_store(sno * mp.mpf(nu) * mp.mpf(nu))
        f['store nu*nu'] = rel_store(mp.mpf(nu) * mp.mpf(nu))
        f['store E*num'] = rel_store(E * mp.mpf(num))
        f['unstore logpower'] = float((mp.mpf(pw) * mp.mpf(lb) - mp.mpf(lp)) * mp.mpf(2) ** 52)
        f['exact ln nu'] = float(-(mp.log(mp.mpf(nu)) - mp.mpf(lnnu)) * mp.mpf(2) ** 52)
        f['store 1/den'] = rel_store(1 / den)
        f['store exp(lnnu)'] = -rel_store(mp.exp(mp.mpf(lnnu)))
        f['store exp(lnb)'] = -rel_store(mp.exp(mp.mpf(lnb)))
        f['store exp(-lnb)'] = rel_store(mp.exp(-mp.mpf(lnb)))
        f['store nu/z'] = rel_store(mp.mpf(nu) / mp.mpf(z))
        f['store nu*nu/z'] = rel_store(mp.mpf(nu) * mp.mpf(nu) / mp.mpf(z))
        feats.append(f)
        margin.append(float((abs(ext(g['corr'])) - THR) / U))
    pickle.dump((feats, margin), open('d5-cache.pkl', 'wb'))
xlflush = [v == '0000000000000000' for v in d['xl']]
def score(fn):
    return sum(1 for f, m, xf in zip(feats, margin, xlflush) if ((m + fn(f)) < 0) == xf)
base = score(lambda f: 0.0)
print('rows', len(margin), 'engine model', base)
names = list(feats[0].keys())
res = []
for n in names:
    for s in (1, -1):
        res.append((score(lambda f, n=n, s=s: s * f[n]), n, s))
res.sort(reverse=True)
for sc, n, s in res: print('%6d %+d  %s' % (sc, s, n))
print('pairs of the best eight:')
top = res[:8]
pr = []
for (s1, n1, g1), (s2, n2, g2) in itertools.combinations(top, 2):
    if n1 == n2: continue
    pr.append((score(lambda f: g1 * f[n1] + g2 * f[n2]), n1, g1, n2, g2))
pr.sort(reverse=True)
for p in pr[:10]: print(p)
