"""Same-z pairs: can one offset per b (shared by the pair) plus per-run offsets fit Excel?"""
import sys, json, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import linprog
R = json.load(open('feats.json')); raw = json.load(open('raw.json'))
runs = collections.OrderedDict()
for r, w in zip(R, raw): runs.setdefault(r['run'], []).append((r, w))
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
for p, q in (('f5.json:3', 'f5.json:4'), ('f5.json:16', 'f5.json:17'), ('f5.json:19', 'f5.json:20'), ('f5.json:11', 'f5.json:12'), ('f5.json:3', 'f5.json:16'), ('f5.json:1', 'f5.json:10')):
    rows = [(r, w) for k in (p, q) for r, w in runs[k] if abs(r['m']) < 8]
    print(p, q, 'shared per-b offset |d|<=1: t %+.3f, |d|<=3: t %+.3f; per-run only %+.3f' % (lp(rows, lambda r, w: w['g']['b'], 1.0), lp(rows, lambda r, w: w['g']['b'], 3.0), lp(rows, lambda r, w: 0, 0.0)))
