import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import series as SR
from series import D, st, score, LD
def corrA(s): return D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
keys = ['nn', 'v', 't2', 'zb1', 'rhs', 'j', 't', 'dj', 'sum']
for k in keys:
    print('%6d  bp1 + %s' % (score(corrA(SR.series(2.0 ** -52, {'bp1': st, k: st}))), k))
