"""Interval-censored residual (relative units of 2^-52 on P) binned by chosen variables (run-8 flip reading)."""
import sys, pickle, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from ld import D, LD, st
F = pickle.load(open('/tmp/fxd1_flip.pkl', 'rb')); A = F['allowed']; frac = F['frac']; P = F['P']; K = 3
Pf = P.astype(np.float64); mP = np.abs(Pf) / 2.0 ** np.floor(np.log2(np.abs(Pf)))
upinf = A[:, K] ^ A[:, K + 1]; dninf = A[:, K] ^ A[:, K - 1]
lo = np.full(len(P), -np.inf); hi = np.full(len(P), np.inf); use = np.zeros(len(P), bool)
m = upinf & A[:, K + 1]; lo[m] = (0.5 - frac[m]) / mP[m]; use |= m
m = upinf & A[:, K]; hi[m] = (0.5 - frac[m]) / mP[m]; use |= m
m = dninf & A[:, K - 1]; hi[m] = (-0.5 - frac[m]) / mP[m]; use |= m
m = dninf & A[:, K]; lo[m] = (-0.5 - frac[m]) / mP[m]; use |= m
def fit_sub(mk):
    l0 = lo[mk]; h0 = hi[mk]
    f = lambda p: -np.sum(np.log(np.maximum(N.cdf((h0 - p[0]) / math.exp(p[1])) - N.cdf((l0 - p[0]) / math.exp(p[1])), 1e-300)))
    r = minimize(f, [0, math.log(0.3)], method='L-BFGS-B'); return r.x, mk.sum()
def bins(name, v, edges):
    out = []
    for a_, b_ in zip(edges, edges[1:]):
        mk = use & (v >= a_) & (v < b_)
        if mk.sum() < 30: out.append('%.3g..%.3g: n %d' % (a_, b_, mk.sum())); continue
        p, n = fit_sub(mk); out.append('%.3g..%.3g: n %d mu %+.2f s %.3f' % (a_, b_, n, p[0], math.exp(p[1])))
    print(name); [print('   ', o) for o in out]
if __name__ == '__main__':
    b = D['b'].astype(np.float64)
    bins('b', b, [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 0.95, 1.0])
    bins('b/(1-b)', b / (1 - b), [0, 0.5, 1, 2, 4, 8, 16, 100])
    lp = np.abs(D['logpower'].astype(np.float64))
    bins('|lp|', lp, [0, 1.5, 2, 2.5, 3, 3.5, 4, 5])
    bins('x', D['x'].astype(np.float64), [0.7, 0.8, 0.85, 0.9, 0.93, 0.96, 1.0])
