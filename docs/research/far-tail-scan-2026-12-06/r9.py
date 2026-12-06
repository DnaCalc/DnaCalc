import ts, eng, subprocess, json, random, math, sys
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new3.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
random.seed(2718)
rows = []
mp.mp.dps = 20
while len(rows) < 250000:
    n = random.randint(40, 3000); p = random.uniform(0.02, 0.9)
    # choose s where the upper tail is near 1e-295 .. 1e-308: solve roughly by scanning k upward from the mean
    lnp, lnq = math.log(p), math.log(1 - p)
    k = int(n * p) + 1; best = None
    # log mass via lgamma
    lo, hi = k, n
    while lo < hi:
        m = (lo + hi) // 2
        lm = math.lgamma(n + 1) - math.lgamma(m + 1) - math.lgamma(n - m + 1) + m * lnp + (n - m) * lnq
        if lm > -690: lo = m + 1
        else: hi = m
    if lo >= n - 1: continue
    for t in range(6):
        s = lo + random.randint(-3, 8)
        s2 = s + random.randint(1, 6)
        if 1 <= s < s2 <= n: rows.append((float(n), p, float(s), float(s2)))
en = run("BINOM.DIST.RANGE", rows)
neg = [(r, e) for r, e in zip(rows, en) if len(e) == 16 and int(e, 16) >> 63 and e != '8000000000000000']
print('far-tail rows', len(rows), 'engine negative on', len(neg))
neg = neg[:600]
xl = ts.ask("BINOM.DIST.RANGE", [r for r, e in neg])
# sum of masses, ascending and descending, by the engine's masses and python adds
res = Counter()
for (r, e), x in zip(neg, xl):
    n, p, s, s2 = r
    ms = [ts.f(v) for v in run("BINOM.DIST", [(float(k), n, p, False) for k in range(int(s), int(s2) + 1)])]
    up_ = 0.0
    for m in ms: up_ += m
    dn = 0.0
    for m in reversed(ms): dn += m
    kind = 'DIV0' if x == 'e:#DIV/0!' else ('zero' if x == '0000000000000000' else ('asc' if ts.h(up_) == x else '') + ('desc' if ts.h(dn) == x else '') or 'other')
    res[(kind, len(ms))] += 1
print(sorted(res.items()))
json.dump({'rows': [[ts.h(v) for v in r] for r, e in neg], 'xl': xl, 'eng': [e for r, e in neg]}, open('r9.json', 'w'))
