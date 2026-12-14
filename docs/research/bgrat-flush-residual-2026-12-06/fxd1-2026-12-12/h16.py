import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L
from x87 import *
from sig import sigma
from icens import nll_fit
def prog_unused(d):
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['S_'] = s
    return mul(mul(v, d['num']), div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z']))
prog = lambda d: d['corr_new']
lo, hi, rel, idx = sigma(prog, 'rust new base', ret=True)
rows = [L[i] for i in idx]
def binfit(name, key, edges):
    k = np.array([key(d) for d in rows], float); print(name)
    for a, b in zip(edges, edges[1:]):
        m = (k >= a) & (k < b)
        if m.sum() < 100: continue
        L0, p = nll_fit(lo[m], hi[m]); print('   %9.4g..%-9.4g n %5d mu %+.3f sigma %.3f' % (a, b, m.sum(), p[0], math.exp(p[1])))
binfit('z', lambda d: float(d['z']), [0, 10, 20, 40, 80, 160, 320, 700])
binfit('b', lambda d: float(d['b']), [0, .2, .4, .6, .8, 1])
binfit('a', lambda d: float(d['a']), [16, 50, 150, 500, 1500, 4000])
binfit('x', lambda d: float(d['x']), [.715, .75, .8, .85, .9, .985])
binfit('mantissa of c (|c|/u / 2^52)', lambda d: 0, [0, 1])
mm = np.log2(1 / rel / 2 ** 52)
for a, b in [(0, .25), (.25, .5), (.5, .75), (.75, 1.01)]:
    m = (mm >= a) & (mm < b); L0, p = nll_fit(lo[m], hi[m]); print('   log2 mantissa %.2f..%.2f n %5d sigma %.3f' % (a, b, m.sum(), math.exp(p[1])))
binfit('|lnbeta|', lambda d: abs(float(d['lnbeta'])), [0, 0.5, 1, 2, 4, 8, 16])
binfit('|lp|', lambda d: abs(float(d['logpower'])), [0, 1, 2, 4, 8, 16])
binfit('lnnu', lambda d: abs(float(d['lnnu'])), [2, 4, 8, 16])
