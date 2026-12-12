import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
for d in L: d['SS'] = div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
def prog(d, order):
    vals = {'lp': d['logpower'], 'z': -d['z'], 'lnnu': -d['lnnu'], 'lnbeta': -d['lnbeta']}
    s, drops = comp(vals[order[0]], [-vals[k] for k in order[1:]])
    v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    return mul(v, d['SS'])
res = []
for order in itertools.permutations(['lp', 'z', 'lnnu', 'lnbeta']):
    if order[0] in ('lnnu',) and order[1] == 'lp': pass
    ok, _ = score(lambda d, o=order: prog(d, o), '', show=False); res.append((ok, order)); print(ok, order, flush=True)
