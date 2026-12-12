import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from hyp import L, score
from x87 import *
from icens import interval
for d in L:
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = v
M = lambda d: mul(mul(d['T1'], d['num']), d['SS'])
A = lambda d: mul(d['T1'], st(mul(d['num'], d['SS'])))
okM, badM = score(M, 'model'); okA, badA = score(A, 'A')
bM, bA = set(badM), set(badA)
print('gained', len(bM - bA), 'lost', len(bA - bM))
# relative difference between A and M, in units of ulp(corr)
diffs = []
for i, d in enumerate(L):
    cm, ca = M(d), A(d)
    ivm = interval(d['q'], cm, d['XL'])
    diffs.append(float((ca - cm) / cm) * 2**52)
diffs = np.array(diffs)
print('A-M relative units: sd %.3f, quantiles' % diffs.std(), np.percentile(diffs, [1, 5, 25, 50, 75, 95, 99]))
for nm, S in (('gained', bM - bA), ('lost', bA - bM)):
    print(nm, 'mean |A-M|', np.abs(diffs[list(S)]).mean())
from sig import sigma
sigma(lambda d: d['corr_new'], 'engine')
sigma(M, 'M'); sigma(A, 'A')
