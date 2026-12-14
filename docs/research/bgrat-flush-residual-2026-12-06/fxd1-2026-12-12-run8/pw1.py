"""Score power-exponent decompositions on the tie instrument (whole programs, no free weights)."""
import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score, EXP, LN
from x87 import *
for d in L:
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T1'] = v
    d['T'] = -d['lnx']
    d['blnT'] = st(mul(d['b'], d['lnbase']))
def chain(vals):
    s, drops = comp(vals[0], vals[1:]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    return v
P = {}
P['model'] = lambda d: mul(mul(d['T1'], d['num']), d['SS'])
P['num=exps(st(b lnT))*T'] = lambda d: mul(mul(d['T1'], mul(exps(d['blnT']), d['T'])), d['SS'])
P['num=st(exps(st(b lnT))*T)'] = lambda d: mul(mul(d['T1'], st(mul(exps(d['blnT']), d['T']))), d['SS'])
P['num=exp2(st(b lnT), lnT) comp'] = lambda d: mul(mul(d['T1'], chain([d['blnT'], -d['lnbase']])), d['SS'])
P['num=exp2(lnT, st(b lnT)) comp'] = lambda d: mul(mul(d['T1'], chain([d['lnbase'], -d['blnT']])), d['SS'])
P['one chain -z,lnnu,lnB,-blnT,-lnT'] = lambda d: mul(chain([-d['z'], d['lnnu'], d['lnbeta'], -d['blnT'], -d['lnbase']]), d['SS'])
P['one chain blnT,lnT first'] = lambda d: mul(chain([d['blnT'], -d['lnbase'], d['z'], d['lnnu'], d['lnbeta']]), d['SS'])
P['chain -z,lnnu,lnB,-blnT then *T'] = lambda d: mul(mul(chain([-d['z'], d['lnnu'], d['lnbeta'], -d['blnT']]), d['T']), d['SS'])
P['chain -z,-blnT,lnnu,lnB then *T'] = lambda d: mul(mul(chain([-d['z'], -d['blnT'], d['lnnu'], d['lnbeta']]), d['T']), d['SS'])
P['T1*num64 (exp(lp) unstored exp)'] = lambda d: mul(mul(d['T1'], expx(d['logpower'])), d['SS'])
P['num = exp(lp64 unstored)'] = lambda d: mul(mul(d['T1'], exps(mul(d['power'], d['lnbase']))), d['SS'])
for k, f in P.items(): score(f, k)
