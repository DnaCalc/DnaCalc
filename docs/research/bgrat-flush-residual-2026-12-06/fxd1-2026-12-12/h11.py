import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
import sno as SN
I = lambda v: v
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = v
def prog(d, a=I, b=I, c=I, e=I, f=I, g=I, h=I, order='std'):
    t1 = d['T1']
    if order == 'std':
        v = a(mul(t1, d['num']))
        s1 = b(mul(d['sno_x'], d['nu'])); s2 = c(mul(s1, d['nu'])); ss = e(div(s2, d['z']))
        return mul(v, ss)
    if order == 'chain':   # ((((t1*num)*sno)*nu)*nu)/z
        v = a(mul(t1, d['num'])); v = b(mul(v, d['sno_x'])); v = c(mul(v, d['nu'])); v = e(mul(v, d['nu'])); return div(v, d['z'])
    if order == 'chain2':  # (((t1*sno)*nu*nu/z)*num
        v = a(mul(t1, d['sno_x'])); v = b(mul(v, d['nu'])); v = c(mul(v, d['nu'])); v = e(div(v, d['z'])); return mul(v, d['num'])
    if order == 'nn':      # t1*num * (sno * (nu*nu/z))
        v = a(mul(t1, d['num'])); w = b(div(mul(d['nu'], d['nu']), d['z'])); return mul(v, c(mul(d['sno_x'], w)))
score(prog, 'base')
for nm in 'abce':
    score(lambda d, nm=nm: prog(d, **{nm: st}), 'store ' + {'a': 't1*num', 'b': 'sno*nu', 'c': 'sno*nu*nu', 'e': 'ssum'}[nm])
for o in ('chain', 'chain2', 'nn'):
    score(lambda d, o=o: prog(d, order=o), 'order ' + o)
    for nm in 'abce':
        score(lambda d, nm=nm, o=o: prog(d, order=o, **{nm: st}), '   order %s store %s' % (o, nm))
