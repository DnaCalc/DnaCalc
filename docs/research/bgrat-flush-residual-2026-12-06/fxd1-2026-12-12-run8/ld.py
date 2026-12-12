"""numpy longdouble (x87 80-bit) port of the tie instrument: leaves as arrays; score(prog) vectorised."""
import sys, pickle, os; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from fractions import Fraction as Fr
assert np.finfo(np.longdouble).nmant == 63
LD = np.longdouble
def fr2ld(v):
    v = Fr(v)
    if v == 0: return LD(0)
    s = -1 if v < 0 else 1; v = abs(v)
    import math
    e = v.numerator.bit_length() - v.denominator.bit_length()
    # scale to 64-bit integer mantissa exactly (inputs are exact 64-bit values)
    m = v / Fr(2) ** (e - 63)
    while m >= 2 ** 64: e += 1; m = v / Fr(2) ** (e - 63)
    while m < 2 ** 63: e -= 1; m = v / Fr(2) ** (e - 63)
    assert m.denominator == 1, 'not a 64-bit value'
    m = m.numerator; hi, lo = m >> 32, m & 0xffffffff
    r = LD(hi) * LD(2 ** 32) + LD(lo)
    return LD(s) * np.ldexp(r, e - 63)
CACHE = '/tmp/fxd1_ld_cache.pkl'
if os.path.exists(CACHE):
    D = pickle.load(open(CACHE, 'rb'))
else:
    from hyp import L
    from x87 import comp, exps, st, mul
    keys = ['a', 'b', 'nu', 'lnx', 'z', 'power', 'lnbase', 'logpower', 'lnnu', 'lnbeta', 'num', 'q', 'x', 'XL', 'sno_x', 'corr_new', 'd1_x', 'd2_x', 'd3_x', 'r', 'w', 'eg_x', 'u_x', 'summ_x']
    D = {k: np.array([fr2ld(d[k]) for d in L]) for k in keys}
    t1 = []
    for d in L:
        s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
        for x in drops: v = st(mul(v, exps(x)))
        t1.append(fr2ld(v))
    D['T1'] = np.array(t1)
    pickle.dump(D, open(CACHE, 'wb'))
N = len(D['a'])
st = lambda v: v.astype(np.float64).astype(LD)
def score(c0):
    cs = c0.astype(np.float64).astype(LD)
    tail = (D['q'] + cs).astype(np.float64)
    return int(np.sum(tail == D['XL'].astype(np.float64)))
if __name__ == '__main__':
    print('N', N)
    SS = D['sno_x'] * D['nu'] * D['nu'] / D['z']
    print('model', score(D['T1'] * D['num'] * SS))
    print('A', score(D['T1'] * st(D['num'] * SS)))
    print('engine corr_new', score(D['corr_new']))
