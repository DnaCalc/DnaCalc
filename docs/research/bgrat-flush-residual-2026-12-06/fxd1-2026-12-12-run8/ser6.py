import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from series import series, D, st, score, LD
X = pickle.load(open('/tmp/fxd1_numx.pkl', 'rb'))
s = series(2.0 ** -52, {'bp1': st})
SS = s * D['nu'] * D['nu'] / D['z']
for nm, num in (('num stored', D['num']), ('num ext rn64(exp(st lp))', X['numx']), ('num ext of unstored lp', X['numx_lp64']), ('num exact-power ext', X['num_exactpow'])):
    print('%6d  A  %s' % (score(D['T1'] * st(num * SS)), nm), '   M %d' % score(D['T1'] * num * SS))
print('numx==num after store', np.sum(st(X['numx']) == D['num']))
