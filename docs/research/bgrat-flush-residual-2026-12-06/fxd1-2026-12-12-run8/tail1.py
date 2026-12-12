import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from ld import D, st, score, LD
import series as SR
from fractions import Fraction as Fr
from rnd import rn53
s = SR.series(2.0 ** -52, {'bp1': st})
c = D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
cs = c.astype(np.float64)
q = D['q'].astype(np.float64); XL = D['XL'].astype(np.float64)
# single rounding: exact q + cs rounded once to binary64
single = np.array([float(rn53(Fr(a) + Fr(b))) for a, b in zip(q, cs)])
dbl = (D['q'] + cs.astype(LD)).astype(np.float64)
print('double-rounded tail matches', np.sum(dbl == XL), ' single-rounded', np.sum(single == XL), ' rows where they differ', np.sum(single != dbl))
