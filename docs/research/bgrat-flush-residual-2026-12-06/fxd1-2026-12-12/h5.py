import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import hyp
from hyp import L, EXP, rn53, rn64, score
from fractions import Fraction as Fr
I = lambda v: v
def running(start, terms, st_prod=rn53):
    s = start
    for t in terms: s = rn53(s - t)
    drop = rn53(start - sum(terms) - s)
    return st_prod(rn53(EXP(s)) * rn53(EXP(drop)))
def compensated(start, terms):
    s = start; fac = []
    for t in terms:
        nxt = rn53(s - t); fac.append(rn53(EXP(rn53(s - nxt - t)))); s = nxt
    v = rn53(EXP(s))
    for f in fac: v = rn53(v * f)
    return v
leaves = {'lp': lambda d: d['logpower'], 'z': lambda d: -d['z'], 'lnnu': lambda d: -d['lnnu'], 'lnbeta': lambda d: -d['lnbeta']}
def tailmul(d, P): return P * d['sno_x'] * d['nu'] * d['nu'] / d['z']
res = []
for keepnum in (False, True):
    names = ['z', 'lnnu', 'lnbeta'] + ([] if keepnum else ['lp'])
    for order in itertools.permutations(names):
        for kind in ('running', 'running-ext', 'compensated'):
            def f(d, order=order, kind=kind):
                vals = [leaves[k](d) for k in order]
                start, terms = vals[0], [-v for v in vals[1:]]
                if kind == 'running': P = running(start, terms)
                elif kind == 'running-ext': P = running(start, terms, st_prod=I)
                else: P = compensated(start, terms)
                if keepnum: P = P * d['num']
                return tailmul(d, P)
            ok, _ = score(f, '', show=False)
            res.append((ok, kind, keepnum, '-'.join(order)))
            print(ok, kind, 'num separate' if keepnum else 'num in exp', '-'.join(order), flush=True)
res.sort(reverse=True); print('best', res[:5])
