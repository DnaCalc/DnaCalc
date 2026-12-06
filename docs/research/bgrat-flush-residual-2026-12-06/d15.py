"""Power check of the run-level single-feature test: plant three known store errors, see what one feature scores."""
import sys, struct, pickle, random
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
import mpmath as mp
mp.mp.prec = 240
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def rs(v): return float((mp.mpf(float(v)) - v) / v * mp.mpf(2) ** 52)
runs = pickle.load(open('d6-cache.pkl', 'rb'))
ms_all = pickle.load(open('d8-cache.pkl', 'rb'))
feats = []
for (lo, hi, g, e) in runs:
    q = {k: mp.mpf(fd(g[k])) for k in ('nu', 'lnx', 'z', 'b')}
    feats.append({'E': rs(mp.exp(-q['z'])), 'J': rs(q['z'] + q['b'] + 1), 'V': rs(mp.mpf(0.25) / q['nu'] ** 2)})
def interval(ms, off):
    lo, hi = -1e9, 1e9
    for m in ms:
        if m + off >= 0: lo = max(lo, -m)
        else: hi = min(hi, -m)
    return lo, hi
planted = [f['E'] + f['J'] + f['V'] for f in feats]
iv = [interval(ms, p) for ms, p in zip(ms_all, planted)]
def count(fn): return sum(1 for (lo, hi), f in zip(iv, feats) if lo < hi and lo <= fn(f) < hi)
print('planted E+J+V: zero', count(lambda f: 0.0), ' E', count(lambda f: f['E']), ' -E', count(lambda f: -f['E']), ' J', count(lambda f: f['J']),
      ' V', count(lambda f: f['V']), ' E+J', count(lambda f: f['E'] + f['J']), ' all', count(lambda f: f['E'] + f['J'] + f['V']), 'of', len(iv))
import statistics
print('sd of planted offset %.3f' % statistics.pstdev(planted))
