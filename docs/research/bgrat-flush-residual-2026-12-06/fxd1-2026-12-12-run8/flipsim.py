"""Would noise on T1 (after the store) also make the flips concentrate near P's midpoint? Simulate both."""
import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st
import series as SR
s = SR.series(2.0 ** -52, {'bp1': st})
P = D['num'] * (s * D['nu'] * D['nu'] / D['z']); Ps = P.astype(np.float64)
rng = np.random.default_rng(5)
def analyse(XL, label):
    K = 3; A = np.zeros((len(Ps), 2 * K + 1), bool)
    for i, k in enumerate(range(-K, K + 1)):
        v = Ps.copy()
        for _ in range(abs(k)): v = np.nextafter(v, np.inf if k > 0 else -np.inf)
        c = D['T1'] * v.astype(LD)
        A[:, i] = (D['q'] + c.astype(np.float64).astype(LD)).astype(np.float64) == XL
    ulp = np.abs(np.nextafter(Ps, np.inf) - Ps).astype(LD)
    frac = ((P - Ps.astype(LD)) / ulp).astype(np.float64)
    up = ~A[:, K] & A[:, K + 1]; nfu = A[:, K] & ~A[:, K + 1]
    h1, _ = np.histogram(frac[up], bins=5, range=(-0.5, 0.5)); h2, _ = np.histogram(frac[nfu], bins=5, range=(-0.5, 0.5))
    print('%-34s wrong %4d  P(flip up | frac bin) %s' % (label, (~A[:, K]).sum(), np.round(h1 / np.maximum(h1 + h2, 1), 2)))
E = 0.35 * 2.0 ** -52
# (1) noise in P before the store
eps = rng.normal(0, E, len(Ps)).astype(LD)
c1 = D['T1'] * st(P * (1 + eps)); XL1 = (D['q'] + c1.astype(np.float64).astype(LD)).astype(np.float64)
analyse(XL1, 'sim: noise in P before store')
# (2) noise on T1 (after the store)
c2 = D['T1'] * (1 + eps) * st(P); XL2 = (D['q'] + c2.astype(np.float64).astype(LD)).astype(np.float64)
analyse(XL2, 'sim: noise on T1 after store')
analyse(D['XL'].astype(np.float64), 'EXCEL')
