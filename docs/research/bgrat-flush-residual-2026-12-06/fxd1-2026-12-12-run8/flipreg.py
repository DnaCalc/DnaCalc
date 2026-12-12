"""Interval-censored regression of Excel's pre-store product error delta (relative units) on signed rounding features."""
import sys, pickle, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from ld import D, LD, st, score
F = pickle.load(open('/tmp/fxd1_flip.pkl', 'rb')); A = F['allowed']; frac = F['frac']; P = F['P']; K = 3
Pf = P.astype(np.float64); mP = np.abs(Pf) / 2.0 ** np.floor(np.log2(np.abs(Pf)))
upinf = A[:, K] ^ A[:, K + 1]     # threshold between k=0 and k=+1
dninf = A[:, K] ^ A[:, K - 1]
lo = np.full(len(P), -np.inf); hi = np.full(len(P), np.inf); use = np.zeros(len(P), bool)
# delta_ulp thresholds -> relative units: delta_rel = delta_ulp / mP
m = upinf & A[:, K + 1]; lo[m] = (0.5 - frac[m]) / mP[m]; use |= m
m = upinf & A[:, K]; hi[m] = (0.5 - frac[m]) / mP[m]; use |= m
m = dninf & A[:, K - 1]; hi[m] = (-0.5 - frac[m]) / mP[m]; use |= m
m = dninf & A[:, K]; lo[m] = (-0.5 - frac[m]) / mP[m]; use |= m
lo, hi = lo[use], hi[use]
print('informative rows', use.sum())
def fit(X):
    k = 0 if X is None else X.shape[1]
    def f(p):
        mu = p[0] + (X @ p[2:] if k else 0); s = math.exp(p[1])
        pr = N.cdf((hi - mu) / s) - N.cdf((lo - mu) / s)
        return -np.sum(np.log(np.maximum(pr, 1e-300)))
    r = minimize(f, np.r_[0, math.log(0.3), np.zeros(k)], method='L-BFGS-B'); return r.fun, r.x
L0, p0 = fit(None); print('no feature: mu %+.3f sigma %.3f nll %.1f' % (p0[0], math.exp(p0[1]), L0))
import series as SR
b, nu, z, lnx = D['b'], D['nu'], D['z'], D['lnx']; one = LD(1)
def rerr(v):   # (st(v) - v)/v in units of 2^-52
    return (((st(v) - v) / v) * LD(2.0 ** 52)).astype(np.float64)
s = SR.series(2.0 ** -52, {'bp1': st})
v = LD(0.25) / (nu * nu); zb1 = z + st(b + one); j1 = zb1 * v; d1 = D['d1_x']
feats = {'v': v, 'nu*nu': nu * nu, '1/nu': one / nu, '(1/nu)^2': (one / nu) ** 2, 'zb1': zb1, 'z+b': z + b, 'j1': j1, 'd1*j1': d1 * j1, 's_no': s,
         's nu': s * nu, 's nu nu': s * nu * nu, 'SS': s * nu * nu / z, 'nu/z': nu / z, 'nu nu/z': nu * nu / z, 'zb1/z': zb1 / z, 'zb1/(4z)': zb1 / (4 * z),
         'd1*zb1': d1 * zb1, 'd1/z': d1 / z, 'd1*nu': d1 * nu, 'num*d1': D['num'] * d1, 'num*s': D['num'] * s, 'num*s*nu': D['num'] * s * nu, 'num/z': D['num'] / z,
         'num*zb1': D['num'] * zb1, 'num*d1*zb1': D['num'] * d1 * zb1, 'T1': D['T1'] * LD(1), 'T1*num': D['T1'] * D['num'], 'b*(b+1)': b * st(b + one),
         '1/z': one / z, 'z*z': z * z, 'lnx*lnx': lnx * lnx, 't2': LD(0.25) * lnx * lnx}
res = []
for nm, V in feats.items():
    x = rerr(V)[use][:, None]
    L1, p1 = fit(x); res.append((L0 - L1, p1[2], math.exp(p1[1]), nm))
for t in sorted(res, reverse=True): print('  dLL %8.2f  w %+.3f  sigma %.3f  %s' % t)
print('--- bins')
s1 = d1 * j1
ratio = np.abs(((s - s1) / s).astype(np.float64))[use]
def fit_sub(mk):
    l0 = lo[mk]; h0 = hi[mk]
    f = lambda p: -np.sum(np.log(np.maximum(N.cdf((h0 - p[0]) / math.exp(p[1])) - N.cdf((l0 - p[0]) / math.exp(p[1])), 1e-300)))
    r = minimize(f, [0, math.log(0.3)], method='L-BFGS-B'); return r.x
def bins(name, v, nb=6):
    qs = np.percentile(v, np.linspace(0, 100, nb + 1)); out = []
    for a_, b_ in zip(qs, qs[1:]):
        mk = (v >= a_) & (v <= b_); p = fit_sub(mk); out.append('%.3g..%.3g: mu %+.2f s %.3f' % (a_, b_, p[0], math.exp(p[1])))
    print('%-12s' % name, ' | '.join(out))
bins('higher/s', ratio)
f2 = lambda k: D[k].astype(np.float64)[use]
bins('z', f2('z')); bins('a', f2('a')); bins('b', f2('b')); bins('x', f2('x'))
bins('mP', mP[use])
bins('m(s)', (lambda v: v / 2 ** np.floor(np.log2(v)))(np.abs(s.astype(np.float64)))[use])
bins('m(num)', (lambda v: v / 2 ** np.floor(np.log2(v)))(np.abs(D['num'].astype(np.float64)))[use])
bins('m(d1)', (lambda v: v / 2 ** np.floor(np.log2(v)))(np.abs(d1.astype(np.float64)))[use])
bins('|lp|', np.abs(f2('logpower')))
cq = np.abs((D['corr_new'] / D['q']).astype(np.float64))[use]
bins('|corr/q|', cq, 8)
uq = np.abs((D['q'] / D['r']).astype(np.float64) / np.abs(s.astype(np.float64)))[use]
bins('|j0/s_no|', uq, 8)
