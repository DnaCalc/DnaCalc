"""Residual vs exponent-rounding features of the power, on the tie instrument."""
import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L, LN, m2f, f2m
from x87 import *
from sig import sigma
from icens import nll_fit
from rnd import rn53, rn64
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
rows = [L[i] for i in idx]; S = 1 / rel
def feat(fn):
    return np.array([float(fn(d)) for d in rows]) * S
T = lambda d: -d['lnx']
F = {}
# exact ln T (true) vs leaf lnbase
F['lnbase err*(b+1)'] = feat(lambda d: (LN(T(d)) - d['lnbase']) * d['power'])
F['lp store err'] = feat(lambda d: d['logpower'] - rn64(d['power'] * d['lnbase']))
F['lp exact vs stored'] = feat(lambda d: d['logpower'] - d['power'] * d['lnbase'])
F['b+1 store err * lnT'] = feat(lambda d: (d['power'] - d['b'] - 1) * d['lnbase'])
F['lp vs exact (b+1)ln(T)'] = feat(lambda d: d['logpower'] - (d['b'] + 1) * LN(T(d)))
# split forms: b*lnT stored + lnT
F['st(b lnT)+lnT vs lp'] = feat(lambda d: rn53(rn64(d['b'] * d['lnbase'])) + d['lnbase'] - d['logpower'])
F['st(st(b lnT)+lnT) vs lp'] = feat(lambda d: rn53(rn64(rn53(rn64(d['b'] * d['lnbase'])) + d['lnbase'])) - d['logpower'])
for sub_name, m in [('all', np.ones(len(rows), bool)), ('|lp|>=4', np.array([abs(float(d['logpower'])) >= 4 for d in rows])), ('|lp|2..4', np.array([2 <= abs(float(d['logpower'])) < 4 for d in rows]))]:
    L0, p0 = nll_fit(lo[m], hi[m]); print(sub_name, 'n', m.sum(), 'base sigma %.3f' % math.exp(p0[1]))
    for nm, v in F.items():
        L1, p1 = nll_fit(lo[m], hi[m], v[m][:, None])
        print('   dLL %8.2f w %+.3f sigma %.3f  sd(f) %.3f  %s' % (L0 - L1, p1[2], math.exp(p1[1]), v[m].std(), nm))
