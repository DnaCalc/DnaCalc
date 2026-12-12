import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score, EXP
from x87 import *
I = lambda v: v
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']])
    d['Ex'] = expx(s); d['F1x'] = expx(drops[0]); d['F2x'] = expx(drops[1])
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z']); d['NUMx'] = expx(d['logpower'])
res = []
for e, f1, f2, p1, p2, nm in itertools.product((st, I), repeat=6):
    def prog(d):
        v = e(d['Ex']); v = p1(mul(v, f1(d['F1x']))); v = p2(mul(v, f2(d['F2x'])))
        return mul(mul(v, nm(d['NUMx'])), d['SS'])
    ok, _ = score(prog, '', show=False)
    lab = ' '.join(n for n, f in zip(('EXP(s)', 'EXP(d1)', 'EXP(d2)', 'prod1', 'prod2', 'num'), (e, f1, f2, p1, p2, nm)) if f is st)
    res.append((ok, lab)); print(ok, 'stored:', lab, flush=True)
