import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score, EXP
from x87 import *
from fractions import Fraction as Fr
for d in L:
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = v
P = {}
P['model'] = lambda d: mul(mul(d['T1'], d['num']), d['SS'])
P['T1*st(num*SS)'] = lambda d: mul(d['T1'], st(mul(d['num'], d['SS'])))
P['T1*st(num*st(SS))'] = lambda d: mul(d['T1'], st(mul(d['num'], st(d['SS']))))
P['st(T1*num)*SS'] = lambda d: mul(st(mul(d['T1'], d['num'])), d['SS'])
P['T1*(num*SS) unstored, inner order'] = lambda d: mul(d['T1'], mul(d['num'], d['SS']))
for k, f in P.items(): score(f, k)
