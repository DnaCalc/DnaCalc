import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N, laplace as LA
from sig import sigma
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
m = 1 / rel / 2 ** 52   # mantissa factor in [1, 2)
def nll(cdf):
    pr = cdf(hi) - cdf(lo); return -np.sum(np.log(np.maximum(pr, 1e-300)))
fits = {}
fits['gauss rel'] = minimize(lambda p: nll(lambda x: N.cdf((x - p[0]) / (math.exp(p[1]) * m))), [0, -0.5]).fun
fits['gauss abs'] = minimize(lambda p: nll(lambda x: N.cdf((x - p[0]) / math.exp(p[1]))), [0, -0.5]).fun
fits['laplace rel'] = minimize(lambda p: nll(lambda x: LA.cdf((x - p[0]) / (math.exp(p[1]) * m))), [0, -0.5]).fun
def unif(w):
    return lambda x: np.clip((x + w) / (2 * w), 0, 1)
fits['uniform rel'] = minimize(lambda p: nll(lambda x: np.clip((x / m + abs(p[0])) / (2 * abs(p[0])), 1e-9, 1 - 1e-9)), [0.8], method='Nelder-Mead').fun
# mixture: point mass at 0 with prob 1-p, gaussian rel sd s with prob p
def mix(p):
    q = 1 / (1 + math.exp(-p[0])); s = math.exp(p[1])
    return nll(lambda x: (1 - q) * (x >= 0) + q * N.cdf(x / (s * m)))
r = minimize(mix, [0, 0], method='Nelder-Mead'); fits['0 + gauss rel (p=%.2f s=%.2f)' % (1 / (1 + math.exp(-r.x[0])), math.exp(r.x[1]))] = r.fun
# sum of k uniform(+-0.5 rel) roundings
for k in (1, 2, 3, 4, 6):
    rng = np.random.default_rng(1); samp = np.sort(rng.uniform(-0.5, 0.5, (200000, k)).sum(1))
    def ecdf(x, w): return np.searchsorted(samp, x / w) / len(samp)
    rr = minimize(lambda p: nll(lambda x: np.clip(ecdf(x / m, abs(p[0])), 1e-9, 1 - 1e-9)), [1.0], method='Nelder-Mead')
    fits['%d uniform roundings rel (scale %.2f)' % (k, abs(rr.x[0]))] = rr.fun
for k, v in sorted(fits.items(), key=lambda p: p[1]): print('%9.1f  %s' % (v, k))
