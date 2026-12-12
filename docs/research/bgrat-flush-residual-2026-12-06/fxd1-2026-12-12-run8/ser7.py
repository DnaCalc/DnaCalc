import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
import series as SR
from series import D, st, score, LD
E = 2.0 ** -52
def corrA(s): return D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
c64 = LD(1) / LD(6); c53 = st(c64)
def mk(f1):
    def dform(k, b, cn, s, c, d):
        if k == 1: return f1(b)
        return st(st(st(b * cn) - cn) + s / LD(k))
    return dform
V = {'model st(st(b c53)-c53)': lambda b: st(st(b * c53) - c53),
     'st(st(b c64)-c64)': lambda b: st(st(b * c64) - c64),
     'st(st(b c64)-c53)': lambda b: st(st(b * c64) - c53),
     'st(st(b c53)-c64)': lambda b: st(st(b * c53) - c64),
     'st(b c64 - c64)': lambda b: st(b * c64 - c64),
     'st(b/6) - 1/6 stored': lambda b: st(st(b / LD(6)) - c53),
     'st(st(b/6)-c64)': lambda b: st(st(b / LD(6)) - c64),
     'st(b*c53) - c53 (ext d1)': lambda b: st(b * c53) - c53,
     'st(b*c64) - c64 (ext d1)': lambda b: st(b * c64) - c64}
for nm, f in V.items():
    s = SR.series(E, {'dform': mk(f), 'bp1': st})
    print('%6d  %s' % (score(corrA(s)), nm))
