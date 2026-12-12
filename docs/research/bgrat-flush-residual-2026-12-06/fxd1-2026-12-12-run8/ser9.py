import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
import series as SR
from series import D, st, score, LD
X = pickle.load(open('/tmp/fxd1_numx.pkl', 'rb'))
nux = X['nu_exact']; nus = D['nu']
print('nu stored == st(nu_ext):', np.sum(st(nux) == nus), ' nu_ext exactly binary64:', np.sum(nux == nus))
def run(nu_series, nu_scale, label):
    save = D['nu']; D['nu'] = nu_series
    s = SR.series(2.0 ** -52, {'bp1': st}); D['nu'] = save
    c = D['T1'] * st(D['num'] * (s * nu_scale * nu_scale / D['z']))
    print('%6d  %s' % (score(c), label))
run(nus, nus, 'stored nu both (model)')
run(nux, nus, 'series v from extended nu, scaling stored nu')
run(nus, nux, 'series stored nu, scaling extended nu')
run(nux, nux, 'extended nu both')
