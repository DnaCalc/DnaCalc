import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import numpy as np, mpmath as mp
from hyp import L, LN, EXP, m2f, f2m
from x87 import *
from sig import sigma
from icens import nll_fit
mp.mp.prec = 160
def prog_unused(d):
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    return mul(mul(v, d['num']), div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z']))
prog = lambda d: d['corr_new']
lo, hi, rel, idx = sigma(prog, 'rust new base', ret=True)
rows = [L[i] for i in idx]; S = 1 / rel
F = {}
def put(nm, f): F[nm] = np.array([float(f(d)) for d in rows]) * S
put('lp err (unstored lp)', lambda d: d['power'] * d['lnbase'] - d['logpower'])
put('power err', lambda d: (d['b'] + 1 - d['power']) * d['lnbase'])
put('L err', lambda d: (LN(-d['lnx']) - d['lnbase']) * d['power'])
put('lnx err via L', lambda d: (LN(d['x']) - d['lnx']) / d['lnx'] * d['power'])
put('lnx err via z', lambda d: -(-d['nu'] * LN(d['x']) - d['z']))
put('z err', lambda d: -(-d['nu'] * d['lnx'] - d['z']))
put('lnnu err', lambda d: -(LN(d['nu']) - d['lnnu']))
put('lnbeta err', lambda d: -(m2f(mp.log(mp.beta(f2m(d['a']), f2m(d['b'])))) - d['lnbeta']))
put('num store', lambda d: -(d['num'] - EXP(d['logpower'])) / EXP(d['logpower']))
put('nu err (a + (b-1)/2)', lambda d: (d['a'] + (d['b'] - 1) / 2 - d['nu']) / d['nu'])
put('power err * lnx-scale', lambda d: (d['b'] + 1 - d['power']))
L0, p0 = nll_fit(lo, hi); print('base sigma %.3f' % math.exp(p0[1]))
res = []
for nm, v in F.items():
    L1, p1 = nll_fit(lo, hi, v[:, None]); res.append((L0 - L1, p1[2], math.exp(p1[1]), nm, np.std(v)))
for r in sorted(res, reverse=True): print('  dLL %8.2f  w %+.3f  sigma %.3f  %-24s (feature sd %.2f)' % r)
import pickle; pickle.dump((lo, hi, rel, idx, F), open('/tmp/h17.pkl', 'wb'))
