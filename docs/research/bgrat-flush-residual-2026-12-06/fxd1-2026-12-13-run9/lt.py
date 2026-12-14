"""Leading-term arrangements: P = st(power * (LT_cand + higher)), higher = S_model - LT_model; score on the tie instrument."""
import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st, score
import series as SR
one = LD(1); I = lambda v: v
s = SR.series(2.0 ** -52, {'bp1': st})
b, z, nu, num, T1 = D['b'], D['z'], D['nu'], D['num'], D['T1']
S = s * nu * nu / z
b1 = st(b + one)
c6 = LD(np.float64(1.0 / 6.0)); c24 = LD(np.float64(1.0 / 24.0)); c12 = LD(np.float64(1.0 / 12.0))
d1 = st(st(b * c6) - c6)
LT0 = d1 * ((z + b1) / (LD(4) * z))
higher = S - LT0
def sc(LT): return score(T1 * st(num * (LT + higher)))
print('model', sc(LT0))
C = {}
bm1 = b - one   # exact for b >= 0.5, rounds in x87 64-bit otherwise? b in (0.02, 0.98): b - 1 needs <= 64 bits -> exact in extended
for nmA, A in (('d1 model', d1), ('st(bm1/6)', st(bm1 / LD(6))), ('st(bm1*c6)', st(bm1 * c6)), ('ext bm1/6', bm1 / LD(6)), ('st(b c6 - c6)', st(b * c6 - c6)),
               ('st(st(bm1)*c6)', st(st(bm1) * c6))):
    for nmB, B in (('(z+b1)/(4z)', (z + b1) / (LD(4) * z)), ('.25+b1/(4z)', LD(0.25) + b1 / (LD(4) * z)), ('.25*st(1+st(b1/z))', LD(0.25) * st(one + st(b1 / z))),
                   ('.25*st(1+b1/z)', LD(0.25) * st(one + b1 / z)), ('.25*(1+st(b1/z))', LD(0.25) * (one + st(b1 / z))), ('st(z+b1)/(4z)', st(z + b1) / (LD(4) * z)),
                   ('st(z+b1)*st(1/z)/4', st(z + b1) * st(one / z) / LD(4)), ('st(st(z+b1)/z)/4', st(st(z + b1) / z) / LD(4)), ('st((z+b1)/z)/4', st((z + b1) / z) / LD(4)),
                   ('(st(z+b)+1)/(4z)', (st(z + b) + one) / (LD(4) * z)), ('((z+b)+1)/(4z)', ((z + b) + one) / (LD(4) * z))):
        for nmM, M in (('ext', I), ('st', st)):
            C['%s | %s | %s' % (nmA, nmB, nmM)] = M(A * B)
# expanded forms: (b-1)/24 + (b^2-1)/(24 z) and variants
bb1 = b * b - one
C['exp: st(bc24-c24) + st(b*b-1)*c24/z'] = st(st(b * c24) - c24) + st(bb1) * c24 / z
C['exp: d1/4 + d1*b1/(4z)'] = d1 / LD(4) + d1 * b1 / (LD(4) * z)
C['exp: d1/4 + st(d1*b1)/(4z)'] = d1 / LD(4) + st(d1 * b1) / (LD(4) * z)
C['exp: d1/4 + st(d1*b1/z)/4'] = d1 / LD(4) + st(d1 * b1 / z) / LD(4)
C['exp: st(d1/4 + d1*b1/(4z))'] = st(d1 / LD(4) + d1 * b1 / (LD(4) * z))
C['exp: (bm1 z + bb1)/(24z)'] = (bm1 * z + st(bb1)) / (LD(24) * z)
C['exp: st(bm1*z) + ...'] = (st(bm1 * z) + bb1) / (LD(24) * z)
C['exp: (st(b z) - z + b b - 1)/(24 z)'] = (st(b * z) - z + bb1) / (LD(24) * z)
C['d1*st(z+b1)*... /z'] = d1 * st(z + b1) / z / LD(4)
C['st(d1*(z+b1))/(4z)'] = st(d1 * (z + b1)) / (LD(4) * z)
C['st(d1*st(z+b1))/(4z)'] = st(d1 * st(z + b1)) / (LD(4) * z)
C['st(d1/z)*(z+b1)/4'] = st(d1 / z) * (z + b1) / LD(4)
res = sorted(((sc(LT), k) for k, LT in C.items()), reverse=True)
for r, k in res: print('%6d  %s' % (r, k))

