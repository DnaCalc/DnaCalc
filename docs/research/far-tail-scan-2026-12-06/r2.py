import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
random.seed(1)
# regenerate the D set of r1.py exactly (same seed and order as r1: E first, then D)
for i in range(20000):
    n = random.randint(2, 400); s = random.randint(0, n - 1); p = random.uniform(0.3, 0.5)
rows = []
for i in range(20000):
    n = random.randint(2, 2000); p = math.exp(random.uniform(math.log(1e-4), math.log(0.999)))
    s = min(n - 1, max(0, int(n * p + random.uniform(0, 12) * math.sqrt(n * p * (1 - p)) + 1)))
    rows.append((float(n), p, float(s), float(n - 1)))
xl = ts.ask("BINOM.DIST.RANGE", rows, chunk=20000)
top = run("BINOM.DIST", [(r[0], r[0], r[1], False) for r in rows])       # p^n as the engine's endpoint mass
DBL_MIN = 2.2250738585072014e-308
tab = Counter()
for r, x, w in zip(rows, xl, top):
    wv = ts.f(w)
    kind = 'zero' if wv == 0 else ('subnormal' if wv < DBL_MIN else 'normal')
    tab[(kind, 'DIV0' if x == 'e:#DIV/0!' else ('err' if x.startswith('e:') else 'number'), 's=n-1' if r[2] == r[3] else 's<n-1')] += 1
for k, v in sorted(tab.items()): print(k, v)
json.dump({'rows': [[ts.h(v) for v in r] for r in rows], 'xl': xl, 'top': top}, open('r2.json', 'w'))
