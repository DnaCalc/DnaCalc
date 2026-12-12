"""sigma of the interval-censored residual for a program; usage as module: sigma(prog)"""
import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L
from icens import interval, nll_fit
def sigma(prog, label='', rows=None, ret=False):
    lo = []; hi = []; rel = []; idx = []
    for i, d in enumerate(L if rows is None else [L[j] for j in rows]):
        c0 = prog(d); iv = interval(d['q'], c0, d['XL'])
        if iv is None: continue
        lo.append(iv[0]); hi.append(iv[1]); rel.append(iv[2]); idx.append(i)
    lo, hi = np.array(lo), np.array(hi)
    L0, p = nll_fit(lo, hi)
    print('%-50s nll %.1f mu %+.3f sigma %.3f' % (label, L0, p[0], math.exp(p[1])), flush=True)
    if ret: return lo, hi, np.array(rel), idx
