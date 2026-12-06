"""Run-level test of the correction sum's stop rule: does adding or dropping the last term land in each run's interval?"""
import json, sys, struct, pickle
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import mpmath as mp
mp.mp.prec = 240
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
runs = pickle.load(open('d6-cache.pkl', 'rb'))
EPS = mp.mpf(2) ** -52
def terms(b, z, nu, lnx, kmax=14):
    v = mp.mpf(0.25) / (nu * nu); t2 = mp.mpf(0.25) * lnx * lnx
    j = mp.mpf(0); t = mp.mpf(1); cn = mp.mpf(1); n2 = mp.mpf(0)
    c = [None] * (kmax + 2); d = [None] * (kmax + 2); out = []
    for k in range(1, kmax + 1):
        bp2n = b + n2
        j = (bp2n * (bp2n + 1) * j + (z + bp2n + 1) * t) * v
        n2 += 2; t *= t2
        cn = cn / (n2 * (n2 + 1)); c[k] = cn
        s = mp.mpf(0); coef = b - k
        for i in range(1, k):
            s += coef * c[i] * d[k - i]; coef += b
        d[k] = (b - 1) * cn + s / k
        out.append(d[k] * j)
    return out
def eng_stop(ts, eps=EPS):
    S = mp.mpf(0)
    for k, t in enumerate(ts):
        S += t
        if abs(t) <= eps * abs(S): return k          # index of last included term
    return len(ts) - 1
rows = []
for lo, hi, g, e in runs:
    if lo >= hi: continue
    q = {k: mp.mpf(fd(g[k])) for k in ('b', 'z', 'nu', 'lnx')}
    ts = terms(q['b'], q['z'], q['nu'], q['lnx'])
    K = eng_stop(ts)
    S = sum(ts[:K + 1])
    rel = [float(t / S * mp.mpf(2) ** 52) for t in ts]     # each term in units of the sum
    rows.append((lo, hi, K, rel, e))
print('runs', len(rows))
from collections import Counter
print('engine last included term index (0-based):', sorted(Counter(r[2] for r in rows).items()))
def count(fn): return sum(1 for lo, hi, K, rel, e in rows if lo <= fn(K, rel) < hi)
# sign convention: corr magnitude scales with |S|; S is negative for b<1 and so is corr; the margin is on |corr|,
# so a relative change r of S changes |corr| by r units.
print('zero offset                              ', count(lambda K, rel: 0.0))
print('drop the last included term              ', count(lambda K, rel: -rel[K]))
print('add one more term                        ', count(lambda K, rel: rel[K + 1]))
print('drop the last two                        ', count(lambda K, rel: -rel[K] - rel[K - 1]))
for th in (0.25, 0.5, 1.0, 2.0, 4.0, 8.0):
    # stop before adding a term whose size is below th units (th * 2^-52 relative): terms below th are never added
    def f(K, rel, th=th):
        off = 0.0
        for k in range(K + 1):
            if abs(rel[k]) < th: off -= rel[k]
        for k in range(K + 1, len(rel)):
            if abs(rel[k]) >= th: off += rel[k]
        return off
    print('keep only terms of at least %.2f units   ' % th, count(f))
# what size is the last included term on the runs that need an offset
need = [(lo if lo > 0 else hi, rel[K], rel[K - 1]) for lo, hi, K, rel, e in rows if not (lo <= 0 < hi)]
print('runs needing an offset:', len(need))
import statistics
print('  median |last term| on them %.3f, on the others %.3f' % (statistics.median(abs(n[1]) for n in need), statistics.median(abs(rel[K]) for lo, hi, K, rel, e in rows if lo <= 0 < hi)))
for n in need[:25]: print('   needed %+.2f   last term %+.4f   one before %+.2f' % n)
