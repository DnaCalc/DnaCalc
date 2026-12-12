import sys, pickle, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
X = pickle.load(open('/tmp/fxd1_t1x.pkl', 'rb'))
from ld import D, st, score, LD
import series as SR
s = SR.series(2.0 ** -52, {'bp1': st})
P = D['num'] * (s * D['nu'] * D['nu'] / D['z'])
E, F1, F2 = X['Ex'], X['F1x'], X['F2x']
I = lambda v: v
print('model', score(st(st(st(E) * st(F1)) * st(F2)) * st(P)))
res = []
for se, s1, s2, sp in itertools.product((st, I), repeat=4):
    for nm, c in {
        'E * st(P F1 F2)': se(E) * sp(P * s1(F1) * s2(F2)),
        'st(E F1) * st(P F2)': st(se(E) * s1(F1)) * sp(P * s2(F2)),
        'st(E F2) * st(P F1)': st(se(E) * s2(F2)) * sp(P * s1(F1)),
        'E * st(st(P F1) F2)': se(E) * st(sp(P * s1(F1)) * s2(F2)),
        'E * st(num * S * F1 * F2) num first': se(E) * sp(D['num'] * s1(F1) * s2(F2) * (s * D['nu'] * D['nu'] / D['z'])),
    }.items():
        lab = nm + ' | stored: ' + ' '.join(n for n, f in zip(('E', 'F1', 'F2', 'P'), (se, s1, s2, sp)) if f is st)
        res.append((score(c), lab))
res.sort(reverse=True)
for r in res[:12]: print(r)
