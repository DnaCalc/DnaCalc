import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
import sno2
from rnd import rn53
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['TN'] = mul(v, d['num'])
def prog(d, s): return mul(d['TN'], div(mul(mul(s, d['nu']), d['nu']), d['z']))
score(lambda d: prog(d, sno2.sno(d)), 'base (python sno2)')
for nm in ('vst', 't2st', 'zbst', 'rhsst', 'facst', 'nn'):
    score(lambda d, nm=nm: prog(d, sno2.sno(d, **{nm: rn53})), 'store ' + nm)
score(lambda d: prog(d, sno2.sno(d, form='div4')), 'j / (4 nu nu)')
score(lambda d: prog(d, sno2.sno(d, form='div4', nn=rn53)), 'j / st(4 nu nu)')
