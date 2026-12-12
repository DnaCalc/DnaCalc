"""Power check of the run-8 flip screen: plant a missing binary64 store in the product P, make synthetic Excel answers,
read flips against the model, and see what |t| the planted feature gets (and how many rows miss)."""
import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st
import series as SR
one = LD(1)
s = SR.series(2.0 ** -52, {'bp1': st})
P = D['num'] * (s * D['nu'] * D['nu'] / D['z'])
d1 = D['d1_x']; z = D['z']; zb1 = z + st(D['b'] + one)
def rerr(v): return (((st(v) - v) / v)).astype(np.float64)   # relative
rng = np.random.default_rng(7)
def synth(Pex):
    c = D['T1'] * st(Pex)
    return (D['q'] + st(c)).astype(np.float64)
def read(XL):
    Ps = P.astype(np.float64); K = 3
    allowed = np.zeros((len(Ps), 2 * K + 1), bool)
    for i, k in enumerate(range(-K, K + 1)):
        v = Ps.copy()
        for _ in range(abs(k)): v = np.nextafter(v, np.inf if k > 0 else -np.inf)
        tail = (D['q'] + st(D['T1'] * v.astype(LD))).astype(np.float64)
        allowed[:, i] = tail == XL
    ulp = np.abs(np.nextafter(Ps, np.inf) - Ps).astype(LD)
    frac = ((P - Ps.astype(LD)) / ulp).astype(np.float64)
    return allowed, frac
def tstat(allowed, frac, f):
    A = allowed; K = 3
    flipup = ~A[:, K] & A[:, K + 1]; flipdn = ~A[:, K] & A[:, K - 1]
    nfu = A[:, K] & ~A[:, K + 1] & (frac > 0.35); nfd = A[:, K] & ~A[:, K - 1] & (frac < -0.35)
    sc = np.r_[f[flipup], -f[flipdn], -f[nfu], f[nfd]]
    return sc.mean() / (sc.std() / math.sqrt(len(sc))), int(flipup.sum() + flipdn.sum())
XLreal = D['XL'].astype(np.float64)
A0, fr0 = read(XLreal)
feats = {'d1*zb1': d1 * zb1, 'zb1/z': zb1 / z, 'd1*zb1/z': d1 * zb1 / z, 'num*d1': D['num'] * d1, 's*nu': s * D['nu']}
print('real Excel:', {k: '%.2f' % tstat(A0, fr0, rerr(v))[0] for k, v in feats.items()}, 'misses', tstat(A0, fr0, rerr(feats['zb1/z']))[1])
for planted in feats:
    for extra in (0.0, 0.25):
        Pex = P * (one + LD(1) * rerr(feats[planted]).astype(LD) * LD(1)) if False else P * (one + rerr(feats[planted]).astype(LD))
        Pex = Pex * (one + LD(extra) * LD(2.0 ** -52) * rng.standard_normal(len(P)).astype(LD))
        A, fr = read(synth(Pex))
        out = {k: '%.1f' % tstat(A, fr, rerr(v))[0] for k, v in feats.items()}
        print('planted %-9s extra sd %.2f: misses %d  t: %s' % (planted, extra, tstat(A, fr, rerr(feats[planted]))[1], out))
