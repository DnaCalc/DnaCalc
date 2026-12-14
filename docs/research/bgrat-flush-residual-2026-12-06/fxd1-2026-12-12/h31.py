import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L, LN
from rnd import rn53, rn64
from fractions import Fraction as Fr
from sig import sigma
from icens import nll_fit
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
rows = [L[i] for i in idx]; S = 1 / rel
dB = np.array([float(rn53(d['b'] + 1) - (d['b'] + 1)) for d in rows])
z = np.array([float(d['z']) for d in rows]); b = np.array([float(d['b']) for d in rows]); nu = np.array([float(d['nu']) for d in rows])
lnx = np.array([float(d['lnx']) for d in rows]); Lb = np.array([float(d['lnbase']) for d in rows]); a = np.array([float(d['a']) for d in rows])
cands = {'1': 1, '1/z': 1 / z, '1/(z+b+1)': 1 / (z + b + 1), 'L': Lb, '1/(b+1)': 1 / (b + 1), 'lnx': lnx, '1/nu': 1 / nu, '1/(1-b)': 1 / (1 - b),
         'b/z': b / z, '1/z^2': 1 / z ** 2, 'ln z': np.log(z), '1/b': 1 / b, 'z': z, '1/sqrt z': 1 / np.sqrt(z)}
L0, p0 = nll_fit(lo, hi)
res = []
for nm, sc in cands.items():
    f = dB * sc * S
    L1, p1 = nll_fit(lo, hi, f[:, None]); res.append((L0 - L1, p1[2], math.exp(p1[1]), nm))
for r in sorted(res, reverse=True): print('  dLL %7.2f  w %+.4g  sigma %.3f  (b+1 rounding) x %s' % r)
