"""z-only candidates for the run-constant residual."""
import sys, struct, pickle
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import mpmath as mp
mp.mp.prec = 260
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
def rs64(v):
    m, e = mp.frexp(v); q = mp.floor(m * mp.mpf(2) ** 64 + mp.mpf(0.5)) / mp.mpf(2) ** 64
    return float((q - m) / m * mp.mpf(2) ** 52)
runs = pickle.load(open('d6-cache.pkl', 'rb'))
L2 = mp.log(2)
feats = {}
def F(n, fn): feats[n] = fn
F('zero', lambda q: 0.0)
F('1/st(exp(z))', lambda q: -rs(mp.exp(q['z'])))
F('st(exp(-z/2))^2', lambda q: 2 * rs(mp.exp(-q['z'] / 2)))
F('st(exp(-z/2))^2 stored', lambda q: 2 * rs(mp.exp(-q['z'] / 2)) + rs(mp.mpf(float(mp.exp(-q['z'] / 2))) ** 2))
F('st(exp(-z/4))^4', lambda q: 4 * rs(mp.exp(-q['z'] / 4)))
F('exp arg z*log2e rounded to 53 bits', lambda q: float((mp.mpf(float(q['z'] / L2)) - q['z'] / L2) * L2 * mp.mpf(2) ** 52) * -1)
F('exp arg z*log2e rounded to 64 bits', lambda q: -float(rs64(q['z'] / L2) * float(q['z'])) )
F('st(z*st(log2e))', lambda q: -float((mp.mpf(float(q['z'] * mp.mpf(float(1 / L2)))) - q['z'] / L2) * L2 * mp.mpf(2) ** 52))
F('st(z/st(ln2))', lambda q: -float((mp.mpf(float(q['z'] / mp.mpf(float(L2)))) - q['z'] / L2) * L2 * mp.mpf(2) ** 52))
F('k*st(ln2) reduction', lambda q: float(mp.floor(q['z'] / L2 + mp.mpf(0.5)) * (mp.mpf(float(L2)) - L2) * mp.mpf(2) ** 52))
F('k*ln2 in 64 bits', lambda q: float(mp.floor(q['z'] / L2 + mp.mpf(0.5)) * (L2 * (1 + mp.mpf(rs64(L2)) * mp.mpf(2) ** -52) - L2) * mp.mpf(2) ** 52))
F('st(z^b)-like: st(ln z)*1', lambda q: float((mp.mpf(float(mp.log(q['z']))) - mp.log(q['z'])) * mp.mpf(2) ** 52))
F('st(ln z)*b', lambda q: float(q['b'] * (mp.mpf(float(mp.log(q['z']))) - mp.log(q['z'])) * mp.mpf(2) ** 52))
F('st(ln z)*(b+1)', lambda q: float((q['b'] + 1) * (mp.mpf(float(mp.log(q['z']))) - mp.log(q['z'])) * mp.mpf(2) ** 52))
F('st(ln xi)*1 (extra)', lambda q: float((mp.mpf(float(mp.log(-q['lnx']))) - mp.log(-q['lnx'])) * mp.mpf(2) ** 52))
F('st(ln xi)*b (extra)', lambda q: float(q['b'] * (mp.mpf(float(mp.log(-q['lnx']))) - mp.log(-q['lnx'])) * mp.mpf(2) ** 52))
rows = []
for lo, hi, g, e in runs:
    if lo >= hi: continue
    q = {k: mp.mpf(fd(g[k])) for k in ('nu', 'lnx', 'z', 'b')}
    rows.append((lo, hi, {n: fn(q) for n, fn in feats.items()}))
res = []
for n in feats:
    for s in (1, -1):
        res.append((sum(1 for lo, hi, f in rows if lo <= s * f[n] < hi), s, n))
res.sort(reverse=True)
for r in res: print('%4d %+d %s' % r)
