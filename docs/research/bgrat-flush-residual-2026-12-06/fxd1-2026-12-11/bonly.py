"""Is the residual a function of b alone? Free per-b offsets + per-run offsets, across runs sharing one b grid."""
import sys, json, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import linprog
R = json.load(open('feats.json')); raw = json.load(open('raw.json'))
runs = collections.OrderedDict()
for r, w in zip(R, raw): runs.setdefault(r['run'], []).append((r, w))
groups = collections.defaultdict(list)
for k, rs in runs.items(): groups[rs[0][1]['g']['b']].append(k)
def lp(rows, keyfn, bound):
    keys = sorted(set(keyfn(r, w) for r, w in rows)); ki = {k: i for i, k in enumerate(keys)}
    rk = sorted(set(r['run'] for r, w in rows)); rki = {k: i for i, k in enumerate(rk)}
    n = len(rk) + len(keys) + 1
    A = np.zeros((len(rows), n)); bv = np.zeros(len(rows))
    for i, (r, w) in enumerate(rows):
        s = -1.0 if r['xl'] == '0000000000000000' else 1.0
        A[i, rki[r['run']]] = -s; A[i, len(rk) + ki[keyfn(r, w)]] = -s; A[i, -1] = 1; bv[i] = s * r['m']
    c = np.zeros(n); c[-1] = -1
    res = linprog(c, A_ub=A, b_ub=bv, bounds=[(-60, 60)] * len(rk) + [(-bound, bound)] * len(keys) + [(-20, 5)], method='highs')
    return res.x[-1]
for b0, ks in groups.items():
    if len(ks) < 2: continue
    rows = [(r, w) for k in ks for r, w in runs[k] if abs(r['m']) < 8]
    print(b0, len(ks), 'runs', ks)
    for bound in (0.5, 1.0, 2.0):
        print('   per-b offset |d|<=%.1f: t = %+.3f   (per-run only: %+.3f)' % (bound, lp(rows, lambda r, w: w['g']['b'], bound), lp(rows, lambda r, w: 0, 0.0)))
