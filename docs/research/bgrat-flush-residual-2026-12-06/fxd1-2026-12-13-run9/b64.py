"""Series in binary64 (every switchable op stored) under the run-8 chain T1 * st(power * S)."""
import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st, score
import series as SR
nu, z, num, T1 = D['nu'], D['z'], D['num'], D['T1']
def run(sw, scale):
    s = SR.series(2.0 ** -52, dict(sw, bp1=st))
    if scale == 'ext': S = s * nu * nu / z
    elif scale == 'st': S = st(st(st(s * nu) * nu) / z)
    elif scale == 'st_nn': S = st(s * st(nu * nu)) / z
    return score(T1 * st(num * S))
keys = ['nn', 'v', 't2', 'rhs', 'zb1', 'j', 't', 'dj', 'sum']
print('model', run({}, 'ext'))
allst = {k: st for k in keys}
for scale in ('ext', 'st', 'st_nn'):
    print('all binary64, scale', scale, run(allst, scale))
# leave one out of all-binary64
for k in keys:
    sw = {kk: st for kk in keys if kk != k}
    print('all but %-4s' % k, run(sw, 'st'), run(sw, 'ext'))
