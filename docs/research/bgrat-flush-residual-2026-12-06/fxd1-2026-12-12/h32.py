import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
import sno2
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['TN'] = mul(v, d['num'])
def prog(d, s): return mul(d['TN'], div(mul(mul(s, d['nu']), d['nu']), d['z']))
score(lambda d: d['corr_new'], 'rust new base')
for zf in ('z+st(b+1)', '(z+b)+1', 'st(z+b)+1', '(z+1)+b'):
    score(lambda d, zf=zf: prog(d, sno2.sno(d, zbform=zf)), 'j numerator ' + zf)
score(lambda d: prog(d, sno2.sno(d, facform='st')), 'stored b + n2 and b + n2 + 1')
