"""More run-constant candidates: stores inside the first recurrence step j_1 = (z + b + 1) * v."""
import json, sys, struct, pickle, os, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import mpmath as mp
mp.mp.prec = 240
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
runs = pickle.load(open('d6-cache.pkl', 'rb'))
feats = {}
def F(name, fn): feats[name] = fn
F('zero', lambda q: 0.0)
F('st(z+b+1)', lambda q: rs(q['z'] + q['b'] + 1))
F('st(z+b)', lambda q: rs(q['z'] + q['b']) * float((q['z'] + q['b']) / (q['z'] + q['b'] + 1)))
F('st(v)', lambda q: rs(mp.mpf(0.25) / q['nu'] ** 2))
F('st(j1)', lambda q: rs((q['z'] + q['b'] + 1) * mp.mpf(0.25) / q['nu'] ** 2))
F('st(z+b+1) then st(j1)', lambda q: rs(q['z'] + q['b'] + 1) + rs(mp.mpf(float(q['z'] + q['b'] + 1)) * mp.mpf(0.25) / q['nu'] ** 2))
F('st(v) then st(j1)', lambda q: rs(mp.mpf(0.25) / q['nu'] ** 2) + rs((q['z'] + q['b'] + 1) * mp.mpf(float(mp.mpf(0.25) / q['nu'] ** 2))))
F('st(1/z)', lambda q: rs(1 / q['z']))
F('st((z+b+1)/z)', lambda q: rs((q['z'] + q['b'] + 1) / q['z']))
F('st(1+(b+1)/z)', lambda q: rs(1 + (q['b'] + 1) / q['z']))
F('st((b+1)/z)*w', lambda q: rs((q['b'] + 1) / q['z']) * float(((q['b'] + 1) / q['z']) / (1 + (q['b'] + 1) / q['z'])))
F('st(exp(-z))', lambda q: rs(mp.exp(-q['z'])))
F('st(exp(-z)*(z+b+1))', lambda q: rs(mp.exp(-q['z']) * (q['z'] + q['b'] + 1)))
F('st(xi)^... st(xi*xi)', lambda q: rs(q['lnx'] ** 2))
F('st(z*z)', lambda q: rs(q['z'] ** 2))
F('st(nu*z)', lambda q: rs(q['nu'] * q['z']))
rows = []
for lo, hi, g, e in runs:
    if lo >= hi: continue
    q = {k: mp.mpf(fd(g[k])) for k in ('nu', 'lnx', 'z', 'lnnu', 'b', 'a')}
    rows.append((lo, hi, {n: fn(q) for n, fn in feats.items()}))
res = []
for n in feats:
    for s in (1, -1):
        res.append((sum(1 for lo, hi, f in rows if lo <= s * f[n] < hi), s, n))
res.sort(reverse=True)
for r in res: print('%4d %+d %s' % r)
