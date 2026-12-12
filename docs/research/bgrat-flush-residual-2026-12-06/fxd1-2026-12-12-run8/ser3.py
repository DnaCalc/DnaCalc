import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from series import series, D, st, score, LD
E = 2.0 ** -52
def corrA(s): return D['T1'] * st(D['num'] * (s * D['nu'] * D['nu'] / D['z']))
def corrM(s): return D['T1'] * D['num'] * (s * D['nu'] * D['nu'] / D['z'])
base = series(E)
print('A base', score(corrA(base)), ' M base', score(corrM(base)))
keys = ['nn', 'v', 't2', 'bp1', 'zb1', 'rhs', 'j', 't', 'dj', 'sum']
res = []
for r in (1, 2):
    for comb in itertools.combinations(keys, r):
        s = series(E, {k: st for k in comb})
        res.append((score(corrA(s)), score(corrM(s)), '+'.join(comb)))
s = series(E, {k: st for k in keys}); res.append((score(corrA(s)), score(corrM(s)), 'ALL'))
# alternative v forms
s = series(E, {'vform': lambda nu, z, lnx: (LD(0.25) * lnx * lnx) / (z * z)}); res.append((score(corrA(s)), score(corrM(s)), 'v = t2/z^2'))
s = series(E, {'vform': lambda nu, z, lnx: LD(0.25) * (LD(1) / nu) ** 2}); res.append((score(corrA(s)), score(corrM(s)), 'v = .25*(1/nu)^2'))
s = series(E, {'vform': lambda nu, z, lnx: LD(0.25) * st(st(LD(1) / nu) ** 2)}); res.append((score(corrA(s)), score(corrM(s)), 'v = .25*st(st(1/nu)^2)'))
s = series(E, {'vform': lambda nu, z, lnx: LD(1) / (LD(4) * nu * nu)}); res.append((score(corrA(s)), score(corrM(s)), 'v = 1/(4 nu nu)'))
s = series(E, {'vform': lambda nu, z, lnx: st(LD(1) / st(LD(4) * nu * nu))}); res.append((score(corrA(s)), score(corrM(s)), 'v = st(1/st(4 nu nu))'))
res.sort(reverse=True)
for r in res[:25]: print(r)
print('...'); 
for r in res[-5:]: print(r)
