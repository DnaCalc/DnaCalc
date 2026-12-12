"""Interval-censored residual of Excel's correction vs the exact model, in units of ulp(st(corr)); feature screening."""
import sys, json, struct, math, pickle
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from fractions import Fraction as Fr
from rnd import rn53, rn64
def step(x, k):
    i = struct.unpack('<q', struct.pack('<d', x))[0]
    if x < 0: i = -(i & 0x7fffffffffffffff)
    i += k
    if i < 0: i = (-i) | (1 << 63)
    return struct.unpack('<d', struct.pack('<Q', i & 0xffffffffffffffff))[0]
def interval(q, c0, XL, K=8):
    """interval [lo, hi] of e = (c - c0)/u such that rn53(rn64(q + rn53(c))) == XL; u = ulp of rn53(c0)"""
    cs0 = float(rn53(c0)); u = Fr(abs(step(cs0, 1) - cs0))
    ks = [k for k in range(-K, K + 1) if rn53(rn64(q + Fr(step(cs0, k)))) == XL]
    if not ks: return None
    lo_c = (Fr(step(cs0, min(ks))) + Fr(step(cs0, min(ks) - 1))) / 2; hi_c = (Fr(step(cs0, max(ks))) + Fr(step(cs0, max(ks) + 1))) / 2
    lo, hi = float((lo_c - c0) / u), float((hi_c - c0) / u)
    if lo > hi: lo, hi = hi, lo
    # gaps within ks (non-contiguous) ignored; whole range used
    if max(ks) == K: hi = 50
    if min(ks) == -K: lo = -50
    return lo, hi, float(u / abs(c0))
def nll_fit(lo, hi, X=None):
    n = len(lo); k = 0 if X is None else X.shape[1]
    def f(p):
        mu, ls = p[0], p[1]; s = math.exp(ls); m = mu + (X @ p[2:] if k else 0)
        pr = N.cdf((hi - m) / s) - N.cdf((lo - m) / s)
        return -np.sum(np.log(np.maximum(pr, 1e-300)))
    r = minimize(f, np.r_[0.0, math.log(0.5), np.zeros(k)], method='L-BFGS-B')
    return r.fun, r.x
if __name__ == '__main__':
    import hyp
    from hyp import L, EXP
    lo = []; hi = []; rel = []; keep = []
    for i, d in enumerate(L):
        d['EZ'] = EXP(-d['z']); d['DEN'] = EXP(d['lnnu'] + d['lnbeta'])
        c0 = d['EZ'] * d['num'] / d['DEN'] * d['sno_x'] * d['nu'] * d['nu'] / d['z']; d['c0'] = c0
        iv = interval(d['q'], c0, d['XL'])
        if iv is None: continue
        lo.append(iv[0]); hi.append(iv[1]); rel.append(iv[2]); keep.append(i)
    lo, hi = np.array(lo), np.array(hi)
    print('rows', len(lo), 'informative (finite bound)', np.sum((lo > -50) | (hi < 50)))
    L0, p = nll_fit(lo, hi); print('no features: nll %.1f mu %+.3f sigma %.3f' % (L0, p[0], math.exp(p[1])))
    pickle.dump({'lo': lo, 'hi': hi, 'rel': np.array(rel), 'keep': keep}, open('/tmp/icens.pkl', 'wb'))
