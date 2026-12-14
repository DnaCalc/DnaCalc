import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
import series as SR
from series import D, st, score, LD
def corrA(s): return D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
base = SR.series(2.0 ** -52, {'bp1': st})
print('base check', score(corrA(base)))
for eps in (2.0 ** -52, 2.0 ** -53, 2.0 ** -51, 1e-15, 2.0 ** -54, 2.0 ** -56, 2.0 ** -60):
    for rule in ('new', 'old'):
        for excl in (0, 1):
            s = SR.series(eps, {'bp1': st, 'rule': rule, 'excl': excl})
            print('%6d  eps %.3g rule %s excl %d   rel change vs base: median %.2e' % (score(corrA(s)), eps, rule, excl, float(np.median(np.abs((s - base) / base)))))
