"""Flat-top runs under the stored-powered-sum model: which st(P)+k ulps give Excel's zero/nonzero, and are flips independent row to row along b?"""
import sys, json, struct, collections; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from fractions import Fraction as Fr
from x87 import comp, exps, st as stF, mul as mulF
from ld import fr2ld, LD
import eng
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json'))
def fh(h): return Fr(struct.unpack('>d', bytes.fromhex(h[-16:]))[0])
T1 = []; leaf = {k: [] for k in ('a', 'b', 'nu', 'lnx', 'z', 'num', 'sno')}
for r in raw:
    g = r['g']
    z, lnnu, lnb = fh(g['z']), fh(g['lnnu']), fh(g['lnbeta'])
    s, drops = comp(-z, [lnnu, lnb]); v = exps(s)
    for x in drops: v = stF(mulF(v, exps(x)))
    T1.append(fr2ld(v))
    for k in ('a', 'b', 'nu', 'lnx', 'z', 'num'): leaf[k].append(fr2ld(fh(g[k])))
    leaf['sno'].append(fr2ld(eng.ext(g['sno'])))
T1 = np.array(T1); L = {k: np.array(v) for k, v in leaf.items()}
# recompute s_no with the stored b + 2n + 1 via series.py on these leaves
import ld as LDM
saveD = dict(LDM.D)
for k in ('b', 'nu', 'z', 'lnx'): LDM.D[k] = L[k]
import series as SR
s = SR.series(2.0 ** -52, {'bp1': LDM.st})
LDM.D.clear(); LDM.D.update(saveD)
print('s_no recomputed equals old engine s_no on', int(np.sum(s == L['sno'])), 'of', len(s))
P = L['num'] * (s * L['nu'] * L['nu'] / L['z']); Ps = P.astype(np.float64)
nz = np.array([r['xl'] != '0000000000000000' for r in raw])
DMIN = LD(2.0 ** -1022)
K = 3; A = np.zeros((len(Ps), 2 * K + 1), bool)
for i, k in enumerate(range(-K, K + 1)):
    v = Ps.copy()
    for _ in range(abs(k)): v = np.nextafter(v, np.inf if k > 0 else -np.inf)
    c = (T1 * v.astype(LD)).astype(np.float64)
    A[:, i] = (np.abs(c) >= 2.0 ** -1022) == nz
print('k=0 consistent', A[:, K].sum(), 'of', len(Ps))
ulp = np.abs(np.nextafter(Ps, np.inf) - Ps).astype(LD); frac = ((P - Ps.astype(LD)) / ulp).astype(np.float64)
wrong = ~A[:, K]
# along each run (ordered as in raw), are wrong rows clustered? compare adjacency of wrong flags to independent expectation
runs = collections.defaultdict(list)
for i, r in enumerate(raw): runs[r['run']].append(i)
adj = tot = 0; pw = wrong.mean()
for k, idx in runs.items():
    w = wrong[idx]
    adj += np.sum(w[1:] & w[:-1]); tot += len(w) - 1
print('wrong rows', wrong.sum(), 'adjacent wrong pairs', adj, 'expected if independent %.1f' % (pw * pw * tot))
up = wrong & A[:, K + 1]; dn = wrong & A[:, K - 1]
h1, _ = np.histogram(frac[up], bins=5, range=(-0.5, 0.5)); h2, _ = np.histogram(frac[dn], bins=5, range=(-0.5, 0.5))
print('flip up frac hist', h1, ' flip down', h2)
