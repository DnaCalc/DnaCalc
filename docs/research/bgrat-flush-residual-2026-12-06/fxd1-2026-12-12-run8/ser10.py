import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
import series as SR
from series import D, st, score, LD
zs = D['z']; zx = D['nu'] * (-D['lnx'])
print('z == st(nu*T):', np.sum(st(zx) == zs))
def run(z_series, z_scale, label):
    save = D['z']; D['z'] = z_series
    s = SR.series(2.0 ** -52, {'bp1': st}); D['z'] = save
    c = D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / z_scale))
    print('%6d  %s' % (score(c), label))
run(zs, zs, 'model')
run(zx, zs, 'series z ext, scale z stored')
run(zs, zx, 'series z stored, scale z ext')
run(zx, zx, 'both ext')
