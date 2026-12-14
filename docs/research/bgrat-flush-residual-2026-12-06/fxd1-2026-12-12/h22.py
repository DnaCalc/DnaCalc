import sys, math, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L
from x87 import *
from rnd import rn53
from sig import sigma
from icens import nll_fit
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
rows = [L[i] for i in idx]; S = 1 / rel
for d in rows:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T'] = v
names = {'T': lambda d: d['T'], 'N': lambda d: d['num'], 'S': lambda d: d['sno_x'], 'n': lambda d: d['nu'], 'm': lambda d: d['nu'], '/z': lambda d: 1 / d['z']}
F = {}
keys = list(names)
for r in range(2, 6):
    for comb in itertools.combinations(keys, r):
        if 'm' in comb and 'n' not in comb: continue
        nm = '*'.join(comb)
        vals = []
        for d in rows:
            P = 1
            for k in comb: P = P * names[k](d)
            vals.append(float((rn53(P) - P) / P))
        F['store ' + nm] = np.array(vals) * S
F['store S alone'] = np.array([float((rn53(d['sno_x']) - d['sno_x']) / d['sno_x']) for d in rows]) * S
L0, p0 = nll_fit(lo, hi); print('base sigma %.3f' % math.exp(p0[1]))
res = []
for nm, v in F.items():
    L1, p1 = nll_fit(lo, hi, v[:, None]); res.append((L0 - L1, p1[2], math.exp(p1[1]), nm))
for r in sorted(res, reverse=True)[:15]: print('  dLL %8.2f  w %+.3f  sigma %.3f  %s' % r)
