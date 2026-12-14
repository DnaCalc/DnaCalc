import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import hyp
from hyp import L, score
from x87 import *
I = lambda v: v
def tail_ext(d, v):  # v * num? then * sno * nu * nu / z in extended (model's order)
    return div(mul(mul(d['sno_x'], d['nu']), d['nu']), d['z'])
def prog(d, numpos='end', numst=I, pst=st, order=('z', 'lnnu', 'lnbeta'), fac='exp', final='pref*ssum'):
    vals = {'z': -d['z'], 'lnnu': -d['lnnu'], 'lnbeta': -d['lnbeta']}
    s, drops = comp(vals[order[0]], [-vals[k] for k in order[1:]])
    facs = [exps(x) if fac == 'exp' else expx(x) for x in drops]
    v = exps(s)
    if numpos == 'first': v = numst(mul(v, d['num']))
    for f in facs: v = pst(mul(v, f))
    if numpos == 'end': v = numst(mul(v, d['num']))
    ssum = tail_ext(d, v)
    return mul(v, ssum)
score(lambda d: d['corr_x'], 'engine model')
score(lambda d: prog(d), 'comp(-z,[lnnu,lnbeta]) x87 double rounding, num at end')
for kw in [dict(pst=I), dict(numst=st), dict(numpos='first'), dict(numpos='first', numst=st), dict(order=('z', 'lnbeta', 'lnnu')), dict(order=('lnnu', 'lnbeta', 'z')), dict(fac='ext')]:
    score(lambda d, kw=kw: prog(d, **kw), 'variant ' + ', '.join('%s=%s' % (k, getattr(v, '__name__', v)) for k, v in kw.items()))
