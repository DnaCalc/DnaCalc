"""lnB fed to the compensated exponential as its pieces (not the stored sum)."""
import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score, EXP
from x87 import *
from rnd import rn53
for d in L:
    d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
def chain(start, terms):
    s, drops = comp(start, terms); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    return v
def pieces(d):
    return {'gl': d['lb_gl'], 'ds': d['lb_ds'], 'l05': d['lb_l05'], 'b': d['b'], 'blab': -d['lb_blab'], 'llh': -d['lb_llh']}
P = {}
P['model'] = lambda d: mul(mul(chain(-d['z'], [d['lnnu'], d['lnbeta']]), d['num']), d['SS'])
order0 = ['gl', 'ds', 'l05', 'b', 'blab', 'llh']
P['pieces model order'] = lambda d: mul(mul(chain(-d['z'], [d['lnnu']] + [pieces(d)[k] for k in order0]), d['num']), d['SS'])
P['exact exponent of leaves'] = lambda d: mul(mul(rn53(rn64(EXP(-d['z'] - d['lnnu'] - sum(pieces(d).values())))), d['num']), d['SS'])
P['exact exponent -z-lnnu-lnB'] = lambda d: mul(mul(rn53(rn64(EXP(-d['z'] - d['lnnu'] - d['lnbeta']))), d['num']), d['SS'])
# partial groupings: (gl+ds) stored, rest pieces
def grp1(d):
    p = pieces(d); s1 = st(add(p['gl'], p['ds']))
    return [d['lnnu'], s1, p['l05'], p['b'], p['blab'], p['llh']]
P['(gl+ds) then pieces'] = lambda d: mul(mul(chain(-d['z'], grp1(d)), d['num']), d['SS'])
def grp2(d):
    p = pieces(d); s1 = st(add(st(add(p['gl'], p['ds'])), p['l05'])); s2 = st(add(s1, p['b']))
    return [d['lnnu'], s2, p['blab'], p['llh']]
P['(gl+ds+l05+b) then blab, llh'] = lambda d: mul(mul(chain(-d['z'], grp2(d)), d['num']), d['SS'])
def grp3(d):
    p = pieces(d); s1 = st(add(st(add(p['gl'], p['ds'])), p['l05'])); s2 = st(add(s1, p['b'])); s3 = st(add(s2, p['blab']))
    return [d['lnnu'], s3, p['llh']]
P['lnB minus last piece, then llh'] = lambda d: mul(mul(chain(-d['z'], grp3(d)), d['num']), d['SS'])
for k, f in P.items(): score(f, k)
