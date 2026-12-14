"""Simulate candidate binary64 programs for the bgrat scaled correction on the flat-top rows; score per-run consistency."""
import sys, json, struct, itertools, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib'); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.')
import numpy as np, mpmath as mp
from fractions import Fraction as Fr
import dbg as D
mp.mp.prec = 200
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2
raw = json.load(open('raw.json'))
def f(h): return struct.unpack('>d', bytes.fromhex(h))[0]
def fext(h): return float(D.ext(h))
cols = collections.defaultdict(list)
for r in raw:
    g = r['g']
    for k in ('a', 'b', 'nu', 'lnx', 'z', 'power', 'lnbase', 'logpower', 'lnnu', 'lnbeta', 'num', 'q', 'r'): cols[k].append(f(g[k]))
    for k in ('den', 'norm', 'ez', 'pref', 'sno', 'ssum', 'd1', 'd2', 'd3'): cols[k + '_x'].append(D.ext(g[k]))
    cols['corr_x'].append(D.ext(g['corr']))
try:
    ex = json.load(open('exact.json'))
except FileNotFoundError:
    ex = {'E': [], 'Den': [], 'Num': []}
    for z, lnnu, lnbeta, lp in zip(cols['z'], cols['lnnu'], cols['lnbeta'], cols['logpower']):
        ex['E'].append(float(mp.exp(-mp.mpf(z)))); ex['Den'].append(float(mp.exp(mp.mpf(lnnu) + mp.mpf(lnbeta)))); ex['Num'].append(float(mp.exp(mp.mpf(lp))))
    json.dump(ex, open('exact.json', 'w'))
A = {k: np.array(v) for k, v in cols.items() if not k.endswith('_x')}
for k in ex: A[k] = np.array(ex[k])
XL = np.array([r['xl'] != '0000000000000000' for r in raw]); RUN = [r['run'] for r in raw]
runs = collections.defaultdict(list)
for i, k in enumerate(RUN): runs[k].append(i)
def score(marg, label='', show=True):
    gaps = []; exact = 0
    for k, idx in runs.items():
        nz = [marg[i] for i in idx if XL[i]]; zz = [marg[i] for i in idx if not XL[i]]
        lo = max(-m for m in nz) if nz else -1e9; hi = min(-m for m in zz) if zz else 1e9
        gaps.append(hi - lo); exact += (lo <= 0 < hi)
    g = np.array(gaps)
    if show: print('%-50s consistent %2d/%d  exact-no-offset %2d  mean gap %+.3f  min %+.2f' % (label, (g > 0).sum(), len(g), exact, g.mean(), g.min()))
    return (g > 0).sum(), g.mean(), exact
def margin_from_last(x, y, op):
    """exact margin (units) of |x op y| against THR, x and y float arrays"""
    out = np.empty(len(x))
    for i in range(len(x)):
        v = Fr(float(x[i])) * Fr(float(y[i])) if op == '*' else Fr(float(x[i])) / Fr(float(y[i]))
        out[i] = float((abs(v) - THR) / U)
    return out
def sno_double(variant=0):
    b, nu, lnx, z = A['b'], A['nu'], A['lnx'], A['z']
    v = 0.25 / (nu * nu); t2 = 0.25 * lnx * lnx
    j = np.zeros_like(b); t = np.ones_like(b); cn = np.ones_like(b); n2 = np.zeros_like(b)
    c = [None] * 31; d = [None] * 31; s_no = np.zeros_like(b)
    for k in range(1, 8):
        bp2n = b + n2; bp2n_p1 = bp2n + 1.0; fac = bp2n * bp2n_p1
        if variant == 1: rhs = (z + bp2n_p1) * t
        else: rhs = (z + bp2n_p1) * t
        j = (fac * j + rhs) * v
        n2 = n2 + 2.0; t = t * t2
        cn = cn / (n2 * (n2 + 1.0)); c[k] = cn
        s = np.zeros_like(b); coef = b - k
        for i in range(1, k): s = s + (coef * c[i]) * d[k - i]; coef = coef + b
        d[k] = (b * cn - cn) + s / k
        s_no = s_no + d[k] * j
    return s_no
if __name__ == '__main__':
    m0 = np.array([float((abs(c) - THR) / U) for c in cols['corr_x']])
    score(m0, 'model (extended)')
    S_ext = np.array([float(x) for x in cols['sno_x']]); S_dbl = sno_double()
    print('s_no double vs stored-ext: equal on', (S_ext == S_dbl).sum(), 'of', len(S_dbl))
    N, E, Den, Dx, nu, z = A['num'], A['E'], A['Den'], np.array([float(x) for x in cols['den_x']]), A['nu'], A['z']
    best = []
    for sname, S in (('S dbl', S_dbl), ('S ext-stored', S_ext)):
        for dname, Dd in (('Den crt', Den), ('Den st(ext)', Dx)):
            fac = {'E': ('*', E), 'N': ('*', N), 'D': ('/', Dd), 'S': ('*', S), 'n1': ('*', nu), 'n2': ('*', nu), 'z': ('/', z)}
            seen = set()
            for perm in itertools.permutations(fac):
                key = tuple('n' if p in ('n1', 'n2') else p for p in perm)
                if key in seen or fac[perm[0]][0] == '/': continue
                seen.add(key)
                acc = fac[perm[0]][1].copy()
                for p in perm[1:-1]:
                    op, val = fac[p]; acc = acc * val if op == '*' else acc / val
                best.append((perm, sname, dname, acc, fac[perm[-1]]))
    print('programs', len(best))
    res = []
    for perm, sname, dname, acc, (op, val) in best:
        # fast approximate margin in float: use exact only for promising
        approx = np.abs(acc * val if op == '*' else acc / val)
        res.append((perm, sname, dname, acc, op, val))
    # exact scoring for all (slow-ish): sample first 300 by cheap proxy? do all but only on near-margin rows
    near = np.where(np.abs(m0) < 6)[0]
    out = []
    for perm, sname, dname, acc, op, val in res:
        mm = m0.copy()
        mm[near] = margin_from_last(acc[near], val[near], op)
        far = np.setdiff1d(np.arange(len(m0)), near)
        c, g, e = score(mm, '', show=False); out.append((c, g, e, ' '.join(key if (key := p) else p for p in perm), sname, dname))
    out.sort(reverse=True)
    for o in out[:15]: print('%2d %+.3f %2d  %s | %s | %s' % o)
