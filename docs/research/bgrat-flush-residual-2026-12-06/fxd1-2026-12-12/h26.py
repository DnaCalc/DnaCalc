import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
from fractions import Fraction as Fr
from rnd import rn53, rn64
import sno2
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['TN'] = mul(v, d['num'])
def prog(d, s): return mul(d['TN'], div(mul(mul(s, d['nu']), d['nu']), d['z']))
score(lambda d: d['corr_new'], 'rust new base')
for nm, f in [('st((b-1) c)', lambda b, c: rn53(rn64((b - 1) * c))), ('st((b-1)/6)', lambda b, c: rn53(rn64((b - 1) / 6))),
              ('exact (b-1)/6', lambda b, c: (b - 1) / 6), ('st(b c - c) one store', lambda b, c: rn53(rn64(rn64(b * c) - c))),
              ('st(st(b-1) c)', lambda b, c: rn53(rn64(rn53(b - 1) * c)))]:
    score(lambda d, f=f: prog(d, sno2.sno(d, d1form=f)), 'd1 = ' + nm)
