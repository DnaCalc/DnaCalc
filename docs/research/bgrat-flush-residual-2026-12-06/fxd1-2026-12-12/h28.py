import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
from rnd import rn53, rn64
import sno2
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['TN'] = mul(v, d['num'])
def prog(d, s, z=None): return mul(d['TN'], div(mul(mul(s, d['nu']), d['nu']), d['z'] if z is None else z))
def with_z(d, zz):
    e = dict(d); e['z'] = zz; return e
score(lambda d: prog(d, sno2.sno(d)), 'base')
score(lambda d: prog(d, sno2.sno(with_z(d, rn64(-d['nu'] * d['lnx'])))), 'series with extended z')
score(lambda d: prog(d, sno2.sno(with_z(d, rn64(-d['nu'] * d['lnx']))), rn64(-d['nu'] * d['lnx'])), 'series and tail with extended z')
score(lambda d: prog(d, sno2.sno(d), rn64(-d['nu'] * d['lnx'])), 'tail with extended z')
