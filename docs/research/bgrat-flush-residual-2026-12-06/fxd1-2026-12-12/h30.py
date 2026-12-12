import sys, math, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L
from x87 import *
from rnd import rn53, rn64
from fractions import Fraction as Fr
from sig import sigma
from icens import nll_fit
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
rows = [L[i] for i in idx]; S = 1 / rel
def relst(x): return float((rn53(x) - x) / x)
F = {}
def put(nm, f, sign=1.0): F[nm] = np.array([sign * f(d) for d in rows]) * S
put('st(nu*nu) (v denominator)', lambda d: relst(rn64(d['nu'] * d['nu'])), -1)
put('st(v)', lambda d: relst(rn64(Fr(1, 4) / rn64(d['nu'] * d['nu']))))
put('st(z + b + 1)', lambda d: relst(rn64(d['z'] + rn64(d['b'] + 1))) * float(d['z'] / (d['z'] + d['b'] + 1)) / float(d['z'] / (d['z'] + d['b'] + 1)))
put('st(j1)', lambda d: relst(rn64(rn64(d['z'] + rn64(d['b'] + 1)) * rn64(Fr(1, 4) / rn64(d['nu'] * d['nu'])))))
put('st(d1*j1)', lambda d: relst(rn64(d['d1_x'] * rn64(rn64(d['z'] + rn64(d['b'] + 1)) * rn64(Fr(1, 4) / rn64(d['nu'] * d['nu']))))))
put('st(b+1) (for j)', lambda d: float((rn53(d['b'] + 1) - (d['b'] + 1)) / (d['z'] + d['b'] + 1)))
put('st(nu/z)', lambda d: relst(d['nu'] / d['z']))
put('st(1/nu)', lambda d: relst(1 / d['nu']), -1)
put('st(nu*nu/z)', lambda d: relst(d['nu'] * d['nu'] / d['z']))
put('st(z/nu)', lambda d: relst(d['z'] / d['nu']), -1)
put('st(-lnx*nu)', lambda d: relst(-d['lnx'] * d['nu']))
L0, p0 = nll_fit(lo, hi); print('base sigma %.3f' % math.exp(p0[1]))
res = []
for nm, v in F.items():
    L1, p1 = nll_fit(lo, hi, v[:, None]); res.append((L0 - L1, p1[2], math.exp(p1[1]), nm, np.std(v)))
for r in sorted(res, reverse=True): print('  dLL %8.2f  w %+.3f  sigma %.3f  %-28s sd %.2f' % r)
