"""Under A (corr = T1 * st(P)), read Excel's stored product as st(P) + k ulp per row."""
import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st, score
from series import series
s = series(2.0 ** -52, {'bp1': st})
P = D['num'] * (s * D['nu'] * D['nu'] / D['z'])
Ps = P.astype(np.float64)
XL = D['XL'].astype(np.float64)
K = 3
allowed = np.zeros((len(Ps), 2 * K + 1), bool)
for i, k in enumerate(range(-K, K + 1)):
    pk = np.array([np.nextafter(p, np.inf) if k > 0 else p for p in Ps]) if False else None
    v = Ps.copy()
    for _ in range(abs(k)): v = np.nextafter(v, np.inf if k > 0 else -np.inf)
    c = D['T1'] * v.astype(LD)
    tail = (D['q'] + c.astype(np.float64).astype(LD)).astype(np.float64)
    allowed[:, i] = tail == XL
ks = np.arange(-K, K + 1)
only0 = allowed[:, K] & (allowed.sum(1) == 1)
det = allowed.sum(1) == 1
print('rows', len(Ps), 'k=0 allowed', allowed[:, K].sum(), 'determined', det.sum(), 'determined k=0', only0.sum())
for k in ks:
    print(' determined k=%+d: %d' % (k, (det & allowed[:, k + K]).sum()))
print('none allowed', (allowed.sum(1) == 0).sum())
# distance of P from its rounding midpoint, in ulps of st(P): frac = (P - st(P))/ulp in (-0.5, 0.5]
ulp = np.abs(np.nextafter(Ps, np.inf) - Ps).astype(LD)
frac = ((P - Ps.astype(LD)) / ulp).astype(np.float64)   # signed, |frac| <= 0.5
# P is negative; nextafter(+inf) moves toward zero (value up). define in value terms
for nm, m in (('all', np.ones(len(Ps), bool)), ('det k=0', only0), ('det k=+1', det & allowed[:, K + 1]), ('det k=-1', det & allowed[:, K - 1])):
    if m.sum(): print('%-10s n %5d  frac quantiles' % (nm, m.sum()), np.percentile(frac[m], [0, 10, 25, 50, 75, 90, 100]).round(3))
pickle.dump({'allowed': allowed, 'frac': frac, 'P': P}, open('/tmp/fxd1_flip.pkl', 'wb'))
