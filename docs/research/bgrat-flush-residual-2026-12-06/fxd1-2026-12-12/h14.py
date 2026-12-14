import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
import sno as SN
from rnd import rn53, rn64
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = mul(v, d['num'])
def prog(d, s): return mul(d['T1'], div(mul(mul(s, d['nu']), d['nu']), d['z']))
score(lambda d: prog(d, d['sno_x']), 'base')
score(lambda d: prog(d, SN.sno(d)), 'python sno (same)')
for nm, kw in [('all binary64', dict(P=rn53, S=rn53)), ('stored dj', dict(djstore=rn53)), ('stored sum', dict(sstore=rn53)), ('stored j', dict(jstore=rn53)),
               ('d unstored', dict(dstore=lambda v: v)), ('c unstored', dict(cstore=lambda v: v)), ('eps 15*2^-52', dict(eps=15 * SN.Fr(2) ** -52)), ('eps 2^-60', dict(eps=SN.Fr(2) ** -60))]:
    score(lambda d, kw=kw: prog(d, SN.sno(d, **kw)), 'sno ' + nm)
score(lambda d: prog(d, st(d['sno_x'])), 'sno stored once')
