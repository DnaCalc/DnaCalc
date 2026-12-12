import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']])
    d['E0'] = exps(s); d['F1'] = exps(drops[0]); d['F2'] = exps(drops[1])
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
def fin(d, T): return mul(mul(T, d['num']), d['SS'])
score(lambda d: fin(d, st(mul(st(mul(d['E0'], d['F1'])), d['F2']))), 'v f1 f2 (current)')
score(lambda d: fin(d, st(mul(st(mul(d['E0'], d['F2'])), d['F1']))), 'v f2 f1')
score(lambda d: fin(d, st(mul(d['E0'], st(mul(d['F1'], d['F2']))))), 'v st(f1 f2)')
score(lambda d: fin(d, st(mul(d['E0'], mul(d['F1'], d['F2'])))), 'v (f1 f2) ext')
score(lambda d: fin(d, mul(st(mul(d['E0'], d['F1'])), d['F2'])), 'st(v f1) f2 ext')
score(lambda d: mul(st(mul(st(mul(st(mul(d['E0'], d['F1'])), d['F2'])), d['num'])), d['SS']), 'current, then st(T num)')
score(lambda d: mul(mul(st(mul(st(mul(d['E0'], d['F1'])), d['num'])), d['F2']), d['SS']), 'v f1 num f2')
score(lambda d: mul(st(mul(st(mul(st(mul(d['E0'], d['num'])), d['F1'])), d['F2'])), d['SS']), 'v num f1 f2 stored')
