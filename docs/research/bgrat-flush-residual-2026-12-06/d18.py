"""Stores of products of b-frozen factors (those containing exp(-z)) as the run-constant residual."""
import sys, struct, pickle, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import mpmath as mp
mp.mp.prec = 260
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
runs = pickle.load(open('d6-cache.pkl', 'rb'))
F = {}
F['zero'] = lambda q: 0.0
E = lambda q: mp.exp(-q['z'])
xi = lambda q: -q['lnx']
zb = lambda q: q['z'] + q['b'] + 1
v = lambda q: mp.mpf(0.25) / q['nu'] ** 2
F['st(E/nu)'] = lambda q: rs(E(q) / q['nu'])
F['st(E*xi)'] = lambda q: rs(E(q) * xi(q))
F['st(E*xi/nu)'] = lambda q: rs(E(q) * xi(q) / q['nu'])
F['st(E*z)'] = lambda q: rs(E(q) * q['z'])
F['st(E/z)'] = lambda q: rs(E(q) / q['z'])
F['st(E*zb)'] = lambda q: rs(E(q) * zb(q))
F['st(E*zb/z)'] = lambda q: rs(E(q) * zb(q) / q['z'])
F['st(E*v)'] = lambda q: rs(E(q) * v(q))
F['st(E*zb*v)'] = lambda q: rs(E(q) * zb(q) * v(q))
F['st(E*xi*xi)'] = lambda q: rs(E(q) * xi(q) ** 2)
F['st(zb*v)'] = lambda q: rs(zb(q) * v(q))
F['st(zb/z)'] = lambda q: rs(zb(q) / q['z'])
F['st(zb/(4z))'] = lambda q: rs(zb(q) / (4 * q['z']))
F['st(xi*zb)'] = lambda q: rs(xi(q) * zb(q))
F['st(xi*zb/nu)'] = lambda q: rs(xi(q) * zb(q) / q['nu'])
F['st(xi/(4nu))'] = lambda q: rs(xi(q) / (4 * q['nu']))
F['st(E) + st(zb)'] = lambda q: rs(E(q)) + rs(zb(q))
F['st(E) + st(v)'] = lambda q: rs(E(q)) + rs(v(q))
F['st(x^a) x^((b-1)/2)'] = lambda q: rs(mp.exp(q['a'] * q['lnx']))
F['st(x^nu) from exact product'] = lambda q: rs(mp.exp(q['nu'] * q['lnx']))
rows = []
for lo, hi, g, e in runs:
    if lo >= hi: continue
    q = {k: mp.mpf(fd(g[k])) for k in ('nu', 'lnx', 'z', 'b', 'a')}
    rows.append((lo, hi, {n: fn(q) for n, fn in F.items()}))
res = []
for n in F:
    for s in (1, -1):
        res.append((sum(1 for lo, hi, f in rows if lo <= s * f[n] < hi), s, n))
res.sort(reverse=True)
for r in res[:14]: print('%4d %+d %s' % r)
print('...', 'lowest', res[-1])
