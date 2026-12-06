"""Simulate what kind of noise on the engine's correction reproduces the observed interval statistics."""
import json, sys, random, pickle
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from d2 import intervals
import os
if os.path.exists('d8-cache.pkl'):
    ms_all = pickle.load(open('d8-cache.pkl', 'rb'))
else:
    d, res = intervals('d4.json')
    ms_all = [r[2] for r in res]
    pickle.dump(ms_all, open('d8-cache.pkl', 'wb'))
def stats(noise_fn):
    empty = 0; outside = 0; hist = [0] * 6
    for ms in ms_all:
        ns = noise_fn(len(ms))
        lo, hi = -1e9, 1e9
        for m, n in zip(ms, ns):
            if m + n >= 0: lo = max(lo, -m)       # "Excel" nonzero
            else: hi = min(hi, -m)
        if lo >= hi: empty += 1; continue
        if not (lo <= 0 < hi):
            outside += 1
            need = lo if lo > 0 else -hi
            hist[min(5, int(need * 4 + 0.5))] += 1
    return empty, outside, hist
random.seed(1)
print('observed: empty 5, outside 190, hist [38, 72, 47, 15, 10, 2] (bins of 0.25 units)')
for h in (0.25, 0.5, 0.75, 1.0):
    print('iid per row uniform +-%.2f      ' % h, stats(lambda n: [random.uniform(-h, h) for _ in range(n)]))
for h in (0.5, 0.75, 1.0, 1.25, 1.5):
    def f(n, h=h):
        c = random.uniform(-h, h); return [c] * n
    print('per run uniform +-%.2f          ' % h, stats(f))
for s in (0.4, 0.5, 0.6, 0.7):
    def f(n, s=s):
        c = random.gauss(0, s); return [c] * n
    print('per run normal sd %.2f          ' % s, stats(f))
def tri(n):
    c = random.uniform(-0.5, 0.5) + random.uniform(-0.5, 0.5); return [c] * n
print('per run sum of two +-0.5        ', stats(tri))
def tri3(n):
    c = sum(random.uniform(-0.5, 0.5) for _ in range(3)); return [c] * n
print('per run sum of three +-0.5      ', stats(tri3))
def mix(n):
    c = random.uniform(-0.5, 0.5); return [c + random.uniform(-0.25, 0.25) for _ in range(n)]
print('per run +-0.5 plus per row +-0.25', stats(mix))
