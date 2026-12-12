"""Per run: largest margin t with offset + slope*k (+ curvature*k^2) along the run's b index separating Excel's zero/non-zero rows."""
import sys, json, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/pylib')
import numpy as np
from scipy.optimize import linprog
raw = json.load(open('/home/koderbot/codex-runs/fxd1/w3/raw.json')); F = json.load(open('/home/koderbot/codex-runs/fxd1/w3/feats.json'))
runs = collections.OrderedDict()
for w, f in zip(raw, F): runs.setdefault(w['run'], []).append(f)
def solve(rows, deg):
    A = []; bv = []
    for k, f in rows:
        if abs(f['m']) > 12: continue
        s = -1.0 if f['xl'] == '0000000000000000' else 1.0
        x = (k - 200) / 200.0
        A.append([-s * x ** p for p in range(deg + 1)] + [1.0]); bv.append(s * f['m'])
    c = np.zeros(deg + 2); c[-1] = -1
    r = linprog(c, A_ub=np.array(A), b_ub=np.array(bv), bounds=[(-60, 60)] * (deg + 1) + [(-20, 5)], method='highs')
    return r.x[-1], r.x[:-1]
tot = collections.Counter()
for run, fs in runs.items():
    rows = list(enumerate(fs))
    out = []
    for deg in (0, 1, 2, 3):
        t, x = solve(rows, deg); out.append('%+.2f' % t); tot[deg] += t > 0
    print(run, ' '.join(out), ' slope %+.2f' % solve(rows, 1)[1][1])
print('consistent runs by degree 0..3:', dict(tot))
