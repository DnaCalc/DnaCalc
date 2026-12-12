"""Heteroscedastic interval-censored fit: residual sd^2 = s0^2 + (c f)^2 for candidate scale features f."""
import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w13'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from bins import lo, hi, use, D
from ld import LD
l0, h0 = lo[use], hi[use]
def fit(f):
    def nll(p):
        s = np.sqrt(math.exp(2 * p[1]) + (p[2] * f) ** 2)
        pr = N.cdf((h0 - p[0]) / s) - N.cdf((l0 - p[0]) / s)
        return -np.sum(np.log(np.maximum(pr, 1e-300)))
    r = minimize(nll, [0, math.log(0.3), 0.1], method='Nelder-Mead', options={'maxiter': 4000, 'xatol': 1e-6, 'fatol': 1e-6}); return r.fun, r.x
def ulp(v): v = np.abs(v); return 2.0 ** (np.floor(np.log2(v)) - 52)
g = lambda k: D[k].astype(np.float64)[use]
lp = g('logpower'); lnL = g('lnbase'); b = g('b'); b1 = b + 1; x = g('x'); z = g('z'); L = -g('lnx')
U = 2.0 ** -52
feats = {'const': np.zeros_like(lp), '|lp|': np.abs(lp), 'ulp(lp)': ulp(lp) / U, 'b1 ulp(lnL)': b1 * ulp(lnL) / U, '|lnL|': np.abs(lnL),
         'ulp(lp)+b1ulp(lnL)': np.sqrt(ulp(lp) ** 2 + (b1 * ulp(lnL)) ** 2) / U, '1/L': 1 / L, 'x/(1-x)': x / (1 - x), 'lp^2': lp ** 2,
         'ulp(lp/ln2)': ulp(lp / math.log(2)) * math.log(2) / U, 'b1 ulp(log2L)': b1 * ulp(lnL / math.log(2)) * math.log(2) / U,
         '|lp| ulp(L)/L': np.abs(lp) * ulp(L) / L / U, 'ulp(L)/L': ulp(L) / L / U}
L0 = fit(feats['const'])[0]
for k, f in feats.items():
    Lk, p = fit(f); print('%-22s dLL %7.2f  s0 %.3f  c %+.3f' % (k, L0 - Lk, math.exp(p[1]), p[2]))
