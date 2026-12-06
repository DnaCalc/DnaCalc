import ts, eng, json, random, math, subprocess, sys
from collections import Counter, defaultdict
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new8.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
DBL_MIN = 2.2250738585072014e-308
def kind(h):
    if h.startswith('e:'): return 'xlerr'
    if h.startswith('E:NotImpl'): return 'REFUSED'
    if h.startswith('E:'): return 'err'
    if len(h) != 16: return 'other'
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < DBL_MIN else 'normal')
dfs = [1.0, 2.0, 3.0, 5.0, 30.0, 1000.0, 100000.0]
lo = {d: 1.0 for d in dfs}; hi = {d: 1e160 for d in dfs}
for it in range(600):
    mid = {d: math.sqrt(lo[d] * hi[d]) for d in dfs}
    r = run("T.DIST", [(mid[d], d, False) for d in dfs])
    for d, h in zip(dfs, r):
        if kind(h) == 'normal': lo[d] = mid[d]
        else: hi[d] = mid[d]
random.seed(2)
rows = []
for d in dfs:
    for i in range(40):
        rows.append((lo[d] * math.exp(random.uniform(-0.02, 0.6)), d, False))
xl = ts.ask("T.DIST", rows); en = run("T.DIST", rows)
tab = defaultdict(Counter)
for r, x, e in zip(rows, xl, en): tab[r[1]][kind(x) + '/' + kind(e)] += 1
print('T.DIST density around the normal range edge (excel/engine):')
for d in dfs: print('   df=%-8d edge x=%.4g  %s' % (d, lo[d], dict(tab[d])))
json.dump({'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}, open('s2.json', 'w'))
