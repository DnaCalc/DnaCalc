import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score, LN, EXP
from x87 import *
from rnd import rn64
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = v; d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
    d['Lx'] = rn64(LN(-d['lnx']))   # extended LN(-lnx)
def prog(d, num):
    return mul(mul(d['T1'], num(d)), d['SS'])
score(lambda d: prog(d, lambda d: d['num']), 'num = st(EXP(st(st(b+1) L)))  [base]')
score(lambda d: prog(d, lambda d: exps(mul(d['power'], d['lnbase']))), 'num = st(EXP(ext (b+1) L))')
score(lambda d: prog(d, lambda d: expx(mul(d['power'], d['lnbase']))), 'num = EXP(ext (b+1) L) unstored')
score(lambda d: prog(d, lambda d: expx(d['logpower'])), 'num = EXP(lp) unstored')
score(lambda d: prog(d, lambda d: st(mul(exps(d['logpower']), exps(st(sub(mul(d['power'], d['lnbase']), d['logpower'])))))), 'num = compensated EXP(lp)*EXP(drop)')
score(lambda d: prog(d, lambda d: exps(st(mul(d['power'], d['Lx'])))), 'num with extended LN(-lnx)')
score(lambda d: prog(d, lambda d: exps(mul(d['power'], d['Lx']))), 'num with extended LN(-lnx), ext product')
score(lambda d: prog(d, lambda d: exps(st(mul(add(d['b'], 1), d['lnbase'])))), 'num with ext b+1')
score(lambda d: prog(d, lambda d: st(mul(exps(st(mul(d['b'], d['lnbase']))), -d['lnx']))), 'num = st(EXP(st(b L)) * (-lnx))')
score(lambda d: prog(d, lambda d: mul(exps(st(mul(d['b'], d['lnbase']))), -d['lnx'])), 'num = EXP(st(b L)) * (-lnx) ext')
