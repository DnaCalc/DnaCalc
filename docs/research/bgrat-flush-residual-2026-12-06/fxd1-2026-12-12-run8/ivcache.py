"""Per row: the interval of Excel's unrounded correction (absolute), from the binary64 corrections that give Excel's tail."""
import sys, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from fractions import Fraction as Fr
from hyp import L
from icens import step
from rnd import rn53, rn64
from ld import fr2ld, LD
K = 12
lo_l, hi_l = [], []
for d in L:
    cs0 = float(rn53(d['corr_new']))
    ks = [k for k in range(-K, K + 1) if rn53(rn64(d['q'] + Fr(step(cs0, k)))) == d['XL']]
    if not ks: lo_l.append(LD(np.nan)); hi_l.append(LD(np.nan)); continue
    kl, kh = min(ks), max(ks)
    a_ = (Fr(step(cs0, kl)) + Fr(step(cs0, kl - 1))) / 2
    b_ = (Fr(step(cs0, kh)) + Fr(step(cs0, kh + 1))) / 2
    assert a_ < b_
    lo = LD(-np.inf) if kl == -K else fr2ld(a_)
    hi = LD(np.inf) if kh == K else fr2ld(b_)
    lo_l.append(lo); hi_l.append(hi)
pickle.dump((np.array(lo_l), np.array(hi_l)), open('/tmp/fxd1_iv.pkl', 'wb'))
lo, hi = np.array(lo_l), np.array(hi_l)
print('rows', len(lo), 'nan', np.isnan(lo).sum(), 'lo finite', np.isfinite(lo).sum(), 'hi finite', np.isfinite(hi).sum(), 'both', (np.isfinite(lo) & np.isfinite(hi)).sum())
