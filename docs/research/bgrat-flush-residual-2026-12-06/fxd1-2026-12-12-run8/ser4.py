import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from series import series, D, st, score, LD
E = 2.0 ** -52
def corrA(s): return D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
b = D['b']; f64 = lambda v: v.astype(np.float64).astype(LD)
bm1_toms = st(st(b - LD(0.5)) - LD(0.5)); bm1_1 = st(b - LD(1))
def mk(f1):
    def dform(k, b, cn, s, c, d):
        if k == 1: return f1(b, cn)
        return st(st(st(b * cn) - cn) + s / LD(k))
    return dform
V = {
 'model st(st(b cn) - cn)': lambda b, cn: st(st(b * cn) - cn),
 'st(b cn - cn)': lambda b, cn: st(b * cn - cn),
 'st((b-1) cn) ext': lambda b, cn: st((b - LD(1)) * cn),
 'st(st(b-1) cn)': lambda b, cn: st(bm1_1 * cn),
 'st(bm1_toms cn)': lambda b, cn: st(bm1_toms * cn),
 'st((b-1)/6)': lambda b, cn: st((b - LD(1)) / LD(6)),
 'st(st(b-1)/6)': lambda b, cn: st(bm1_1 / LD(6)),
 'st(b/6 - 1/6) ext': lambda b, cn: st(b / LD(6) - LD(1) / LD(6)),
 'st(st(b/6) - st(1/6))': lambda b, cn: st(st(b / LD(6)) - cn),
 'b cn - cn unstored': lambda b, cn: b * cn - cn,
 'st(b cn) - cn unstored': lambda b, cn: st(b * cn) - cn,
}
for nm, f in V.items():
    for bp in (0, 1):
        S = {'dform': mk(f)}
        if bp: S['bp1'] = st
        s = series(E, S)
        print('%6d  bp1=%d  %s' % (score(corrA(s)), bp, nm))
