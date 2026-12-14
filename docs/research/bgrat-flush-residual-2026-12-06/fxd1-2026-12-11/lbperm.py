"""Orders of summing ln B's pieces (and LN(nu)) with every partial sum stored; score on flat-top runs."""
import sys, json, struct, itertools, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib'); sys.path.insert(0, '.')
import numpy as np
from fractions import Fraction as Fr
import dbg as D
raw = json.load(open('raw.json'))
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2
def f(h): return struct.unpack('>d', bytes.fromhex(h))[0]
cols = collections.defaultdict(list)
for r in raw:
    g = r['g']
    for k in ('gl', 'ds', 'l05', 'blab', 'llh', 'lab', 'sl', 'sab'): cols[k].append(f(g['lb_' + k]))
    for k in ('b', 'lnnu', 'lnbeta'): cols[k].append(f(g[k]))
A = {k: np.array(v) for k, v in cols.items()}
m0 = np.array([float((abs(D.ext(r['g']['corr'])) - THR) / U) for r in raw])
XL = np.array([r['xl'] != '0000000000000000' for r in raw]); runs = collections.defaultdict(list)
for i, r in enumerate(raw): runs[r['run']].append(i)
def score(marg):
    gaps = []
    for k, idx in runs.items():
        idx = np.array(idx); mm = marg[idx]; xl = XL[idx]
        lo = (-mm[xl]).max() if xl.any() else -1e9; hi = (-mm[~xl]).min() if (~xl).any() else 1e9
        gaps.append(hi - lo)
    g = np.array(gaps); return (g > 0).sum(), g.mean(), g.min()
ref = A['lnnu'] + A['lnbeta']  # exact (representable) in the model
print('model', score(m0))
terms = {'gl': A['gl'], 'ds': A['ds'], 'l05': A['l05'], 'b': A['b'], '-blab': -A['blab'], '-llh': -A['llh'], 'lnnu': A['lnnu']}
res = []
for withnu in (False, True):
    names = [k for k in terms if withnu or k != 'lnnu']
    for perm in itertools.permutations(names):
        s = terms[perm[0]].copy()
        for p in perm[1:]: s = s + terms[p]
        tot = s if withnu else s + A['lnnu']  # lnnu added in the register when not in the chain: treat as exact
        if not withnu:
            # extended add then exp: exact-ish sum of two doubles
            delta = -((s - A['lnbeta']).astype(np.float64)) * 2.0 ** 52
        else:
            delta = -(tot - ref) * 2.0 ** 52
        c, g, mn = score(m0 + delta); res.append((c, g, mn, withnu, ' '.join(perm)))
res.sort(key=lambda t: (-t[0], -t[1]))
for r in res[:12]: print('%2d %+.3f %+.2f nu-in-chain=%s  %s' % r)
