import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L
from rnd import rn53, rn64
from fractions import Fraction as Fr
def rz53(v):
    r = rn53(v)
    if abs(r) > abs(v): r = r - (Fr(math.ulp(float(abs(r)))) if r > 0 else -Fr(math.ulp(float(abs(r)))))
    return r
def sc(fn, label):
    ok = sum(fn(d) == d['XL'] for d in L); print('%-50s %5d / %d' % (label, ok, len(L)))
sc(lambda d: rn53(rn64(d['q'] + rn53(d['corr_new']))), 'st(q + st(corr))  [rust new]')
sc(lambda d: rn53(rn64(d['q'] + d['corr_new'])), 'st(q + corr_ext)')
sc(lambda d: rn53(rn64(d['q'] + rz53(d['corr_new']))), 'st(q + st_rz(corr))')
sc(lambda d: rn53(d['q'] + rn53(d['corr_new'])), 'single rounding q + st(corr)')
