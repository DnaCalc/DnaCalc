"""Run-level test: which b-independent rounding error lands inside each run's admissible offset interval."""
import json, sys, struct, pickle, os, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from fractions import Fraction as Fr
import mpmath as mp
from d2 import intervals, ext
mp.mp.prec = 240
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)      # relative store error, units
def rs64(v):
    # relative error of rounding to 64 significant bits, in units of 2^-52 (tiny)
    m, e = mp.frexp(v); q = mp.floor(m * mp.mpf(2) ** 64 + mp.mpf(0.5)) / mp.mpf(2) ** 64
    return float((q - m) / m * mp.mpf(2) ** 52)
if os.path.exists('d6-cache.pkl'):
    runs = pickle.load(open('d6-cache.pkl', 'rb'))
else:
    d, res = intervals('d4.json')
    runs = []
    for (lo, hi, ms, g), e in zip(res, d['edges']):
        runs.append((lo, hi, {k: g[k] for k in g}, e))
    pickle.dump(runs, open('d6-cache.pkl', 'wb'))
feats = {}
def F(name, fn): feats[name] = fn
F('zero', lambda q: 0.0)
F('2*st(1/nu)', lambda q: 2 * rs(1 / q['nu']))
F('st(1/nu)', lambda q: rs(1 / q['nu']))
F('st(nu^2)', lambda q: -rs(q['nu'] ** 2))
F('st(0.25/nu^2)', lambda q: rs(mp.mpf(0.25) / q['nu'] ** 2))
F('st((1/nu)^2) of stored 1/nu', lambda q: 2 * rs(1 / q['nu']) + rs(mp.mpf(float(1 / q['nu'])) ** 2))
F('st(exp(-z))', lambda q: rs(mp.exp(-q['z'])))
F('st(xi/nu)', lambda q: rs(-q['lnx'] / q['nu']))
F('st(z/nu)', lambda q: rs(q['z'] / q['nu']))
F('st(z/nu^2)', lambda q: rs(q['z'] / q['nu'] ** 2))
F('st(nu/z)', lambda q: rs(q['nu'] / q['z']))
F('st(1/z)', lambda q: rs(1 / q['z']))
F('st(lnx^2/4)', lambda q: rs(q['lnx'] ** 2 / 4))
F('st(exp(lnnu))', lambda q: -rs(mp.exp(q['lnnu'])))
F('st(exp(-lnnu))', lambda q: rs(mp.exp(-q['lnnu'])))
F('z exact vs stored (x1/256)', lambda q: float((q['z'] - (-q['nu'] * q['lnx'])) * mp.mpf(2) ** 52) / 256)
rows = []
for lo, hi, g, e in runs:
    if lo >= hi: continue
    q = {k: mp.mpf(fd(g[k])) for k in ('nu', 'lnx', 'z', 'lnnu', 'lnbeta', 'logpower', 'lnbase', 'power')}
    rows.append((lo, hi, {n: fn(q) for n, fn in feats.items()}))
print('runs with a non-empty interval:', len(rows))
res = []
for n in feats:
    for s in (1, -1):
        inside = sum(1 for lo, hi, f in rows if lo <= s * f[n] < hi)
        res.append((inside, s, n))
res.sort(reverse=True)
for r in res: print('%4d %+d %s' % r)
names = [n for n in feats if n != 'zero']
pr = []
for n1, n2 in itertools.combinations(names, 2):
    for s1 in (1, -1):
        for s2 in (1, -1):
            pr.append((sum(1 for lo, hi, f in rows if lo <= s1 * f[n1] + s2 * f[n2] < hi), s1, n1, s2, n2))
pr.sort(reverse=True)
print('best pairs:')
for p in pr[:8]: print(p)
