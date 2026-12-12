import sys, pickle, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import os
import numpy as np
CA = '/tmp/fxd1_t1x.pkl'
if not os.path.exists(CA):
    from hyp import L
    from x87 import comp, expx
    from ld import fr2ld
    out = {'Ex': [], 'F1x': [], 'F2x': []}
    for d in L:
        s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']])
        out['Ex'].append(fr2ld(expx(s))); out['F1x'].append(fr2ld(expx(drops[0]))); out['F2x'].append(fr2ld(expx(drops[1])))
    pickle.dump({k: np.array(v) for k, v in out.items()}, open(CA, 'wb'))
X = pickle.load(open(CA, 'rb'))
from ld import D, st, score, LD
import series as SR
s = SR.series(2.0 ** -52, {'bp1': st})
P = D['num'] * (s * D['nu'] * D['nu'] / D['z'])
I = lambda v: v
res = []
for e, f1, f2, p1, p2, pp in itertools.product((st, I), repeat=6):
    v = e(X['Ex']); v = p1(v * f1(X['F1x'])); v = p2(v * f2(X['F2x']))
    res.append((score(v * pp(P)), ' '.join(n for n, f in zip(('EXP(s)', 'EXP(d1)', 'EXP(d2)', 'prod1', 'prod2', 'P'), (e, f1, f2, p1, p2, pp)) if f is st)))
res.sort(reverse=True)
for r in res[:12]: print(r)
# other orders: (Ex*P)*F1*F2 etc
for nm, c in {'st(st(Ex*F1)*F2) * st(P)': st(st(st(X['Ex']) * st(X['F1x'])) * st(X['F2x'])) * st(P),
              'Ex*(F1*F2) all st': st(X['Ex']) * st(st(X['F1x']) * st(X['F2x'])) * st(P),
              'st(Ex*st(P))*F1*F2': st(st(st(X['Ex']) * st(P)) * st(X['F1x'])) * st(X['F2x']),
              'st(st(Ex*F1)*st(P))*F2': st(st(st(X['Ex']) * st(X['F1x'])) * st(P)) * st(X['F2x'])}.items():
    print(score(c), nm)
