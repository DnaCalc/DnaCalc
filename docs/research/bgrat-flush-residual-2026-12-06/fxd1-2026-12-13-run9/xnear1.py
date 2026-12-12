import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w13'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from bins import lo, hi, use, D, A, frac, K, mP
g = lambda k: D[k].astype(np.float64)
x = g('x'); a = g('a'); b = g('b'); z = g('z'); lp = g('logpower')
wrong = ~A[:, K]
for th in (0.9, 0.93):
    m = x > th
    print('x >', th, 'rows', m.sum(), 'informative', (use & m).sum(), 'k=0 not allowed', (wrong & m).sum(), 'rate %.3f' % ((wrong & m).sum() / m.sum()))
m = x <= 0.9; print('x <= 0.9 rows', m.sum(), 'wrong', (wrong & m).sum(), 'rate %.3f' % ((wrong & m).sum() / m.sum()))
sel = np.where((x > 0.93) & use)[0]
for i in sel:
    print('x %.4f a %8.2f b %.3f z %7.2f lp %+.2f frac %+.3f mP %.3f lo %+.2f hi %+.2f allowed %s' % (x[i], a[i], b[i], z[i], lp[i], frac[i], mP[i], lo[i], hi[i], ''.join('1' if v else '.' for v in A[i])))
