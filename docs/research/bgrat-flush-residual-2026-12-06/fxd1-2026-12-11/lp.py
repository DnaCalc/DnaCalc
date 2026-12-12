"""LP: largest margin t with per-run offsets and feature weights (bounded) separating Excel's zero / non-zero rows."""
import sys, json
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import linprog
R = json.load(open(sys.argv[1] if len(sys.argv) > 1 and sys.argv[1].endswith('.json') else 'feats.json'))
R = [r for r in R if abs(r['m']) < 8]
runs = sorted(set(r['run'] for r in R)); ri = {k: i for i, k in enumerate(runs)}
names = list(R[0]['F'])
def solve(use, bound=4.0, per_run=True):
    nr = len(runs) if per_run else 1; K = len(use); n = nr + K + 1
    A = np.zeros((len(R), n)); bvec = np.zeros(len(R))
    for i, r in enumerate(R):
        s = -1.0 if r['xl'] == '0000000000000000' else 1.0
        A[i, ri[r['run']] if per_run else 0] = -s
        for k, nm in enumerate(use): A[i, nr + k] = -s * r['F'][nm]
        A[i, -1] = 1.0; bvec[i] = s * r['m'] - (1e-9 if s < 0 else 0)
    c = np.zeros(n); c[-1] = -1
    bounds = [(-60, 60)] * nr + [(-bound, bound)] * K + [(-20, 5)]
    A = np.nan_to_num(A); res = linprog(c, A_ub=A, b_ub=bvec, bounds=bounds, method="highs")
    if res.x is None: print(res.message); return -99, np.zeros(K)
    return res.x[-1], res.x[nr:nr + K]
if __name__ == '__main__':
    t0, _ = solve([]); print('rows', len(R), 'runs', len(runs), 'baseline t %.3f' % t0)
    t, w = solve(names); print('all features t %.3f' % t)
    for nm, x in sorted(zip(names, w), key=lambda p: -abs(p[1])): print('   %+.3f %s' % (x, nm))
    print('single features:')
    out = []
    for nm in names:
        t1, w1 = solve([nm]); out.append((t1, w1[0], nm))
    for t1, w1, nm in sorted(out, reverse=True)[:15]: print('   t %.3f w %+.3f %s' % (t1, w1, nm))
