import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
from hyp import L, EXP, LN
from rnd import rn64, rn53
from ld import fr2ld
import numpy as np
from fractions import Fraction as Fr
out = {}
out['numx'] = np.array([fr2ld(rn64(EXP(d['logpower']))) for d in L])
out['numx_lp64'] = np.array([fr2ld(rn64(EXP(rn64(d['power'] * d['lnbase'])))) for d in L])
out['num_exactpow'] = np.array([fr2ld(rn64(EXP((d['b'] + 1) * LN(-d['lnx'])))) for d in L])
out['nu_exact'] = np.array([fr2ld(rn64(d['a'] + (d['b'] - 1) / 2)) for d in L])
pickle.dump(out, open('/tmp/fxd1_numx.pkl', 'wb'))
