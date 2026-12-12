"""Power formations under the run-8 chain T1 * st(power * S): score each on the 11,861-row tie instrument."""
import sys, pickle, os; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from fractions import Fraction as Fr
CACHE = '/tmp/fxd1_pw3.pkl'
if os.path.exists(CACHE):
    V = pickle.load(open(CACHE, 'rb'))
else:
    from hyp import L, EXP, LN
    from rnd import rn64, rn53
    from ld import fr2ld
    import mpmath as mp
    mp.mp.prec = 200
    ln2 = LN(Fr(2))
    V = {k: [] for k in ('b_extprod', 'c_extlog', 'd_allext', 'e_base2', 'f_b1exact', 'g_lnL_of_extlnx', 'h_exp2_split')}
    for d in L:
        b1 = rn53(d['b'] + 1); T = -d['lnx']
        lnT_ext = rn64(LN(T)); lnT_st = d['lnbase']
        V['b_extprod'].append(rn53(rn64(EXP(rn64(b1 * lnT_st)))))
        V['c_extlog'].append(rn53(rn64(EXP(rn53(rn64(b1 * lnT_ext))))))
        V['d_allext'].append(rn53(rn64(EXP(rn64(b1 * lnT_ext)))))
        l2 = rn53(rn64(LN(T) / ln2)); e2 = rn53(rn64(b1 * l2))
        V['e_base2'].append(rn53(rn64(EXP(e2 * ln2))))
        V['f_b1exact'].append(rn53(rn64(EXP(rn53(rn64((d['b'] + 1) * lnT_st))))))
        lnx_ext = rn64(LN(d['x']))   # -ln x unstored (extended)
        V['g_lnL_of_extlnx'].append(rn53(rn64(EXP(rn53(rn64(b1 * rn53(rn64(LN(-lnx_ext)))))))))
        # x87 F2XM1/FSCALE style: integer and fraction of the base-2 exponent in extended
        t = rn64(rn64(b1 * lnT_st) / ln2); n = round(float(t)); f = rn64(t - n)
        V['h_exp2_split'].append(rn53(rn64(rn64(EXP(f * ln2)) * Fr(2) ** n)))
    V = {k: np.array([fr2ld(v) for v in vs]) for k, vs in V.items()}
    pickle.dump(V, open(CACHE, 'wb'))
from ld import D, LD, st, score
import series as SR
s = SR.series(2.0 ** -52, {'bp1': st})
S = s * D['nu'] * D['nu'] / D['z']
print('model (stored power)', score(D['T1'] * st(D['num'] * S)))
for k, num in V.items():
    print('%-18s %6d   power equal to model %d' % (k, score(D['T1'] * st(num * S)), int(np.sum(num == D['num']))))
