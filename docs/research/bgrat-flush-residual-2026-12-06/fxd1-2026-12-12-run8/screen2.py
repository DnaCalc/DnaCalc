import sys, pickle, math, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, LD, st, score
import series as SR
F = pickle.load(open('/tmp/fxd1_flip.pkl', 'rb')); A = F['allowed']; frac = F['frac']; K = 3
flipup = ~A[:, K] & A[:, K + 1]; flipdn = ~A[:, K] & A[:, K - 1]
# no-flip informative rows where frac is close to the midpoint (|0.5-|frac|| < 0.15): delta was small or opposite
nfu = A[:, K] & ~A[:, K + 1] & (frac > 0.35); nfd = A[:, K] & ~A[:, K - 1] & (frac < -0.35)
s = SR.series(2.0 ** -52, {'bp1': st})
one = LD(1)
base = {'nu': D['nu'], 'z': D['z'], 'T': -D['lnx'], 'zb1': D['z'] + st(D['b'] + one), 'd1': D['d1_x'], 'num': D['num'], 'b': D['b'], 'b1': st(D['b'] + one),
        'q': D['q'], 'r': D['r'], 'T1': D['T1'], 's': s, 'a': D['a'], 'bm1': D['b'] - one, 'x': D['x'], 'y': one - D['x']}
names = list(base)
def rerr(v): return (((st(v) - v) / v) * LD(2.0 ** 52)).astype(np.float64)
res = []
for r in (1, 2, 3):
    for comb in itertools.combinations(names, r):
        for ex in itertools.product((-2, -1, 1, 2), repeat=r):
            if r == 1 and ex[0] == 1: continue   # leaves already binary64 (except s, zb1)
            v = one
            for n, e in zip(comb, ex):
                v = v * {1: base[n], -1: one / base[n], 2: base[n] * base[n], -2: one / (base[n] * base[n])}[e]
            f = rerr(v)
            # statistic: flips up should have f>0 (weight +1) ; flips down f<0 ; near-mid no-flips the opposite
            sc = np.r_[f[flipup], -f[flipdn], -f[nfu], f[nfd]]
            t = sc.mean() / (sc.std() / math.sqrt(len(sc)) + 1e-12)
            res.append((abs(t), t, '*'.join('%s^%d' % (n, e) for n, e in zip(comb, ex))))
res.sort(reverse=True)
print('features', len(res))
for t in res[:30]: print('  |t| %.2f  t %+.2f  %s' % t)
