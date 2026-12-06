import json, os, ts, eng, subprocess, random, math, time, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'
seed = int(sys.argv[1]); N = int(sys.argv[2]); out = sys.argv[3]
random.seed(seed)
rows = []
while len(rows) < N:
    n = int(math.exp(random.uniform(math.log(4e5), math.log(2.0e9))))
    p = random.uniform(0.001, 0.999)
    k = round(n * p + random.uniform(-4, 4) * math.sqrt(n * p * (1 - p)))
    if 0 < k < n: rows.append((float(k), float(n), p, False))
t = time.time()
xl = ts.ask("BINOM.DIST", rows, chunk=20000)
print('excel secs %.0f' % (time.time() - t)); sys.stdout.flush()
text = '\n'.join('BINOM.DIST ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
en = subprocess.run([NEW], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
c = Counter(eng.ulp(e, x) for e, x in zip(en, xl))
print('large-n masses: match', c[0], 'of', len(rows), {k: v for k, v in sorted(c.items(), key=lambda t: str(t[0])) if k != 0})
bad = [([ts.h(v) for v in r[:3]] + [False], x, e) for r, e, x in zip(rows, en, xl) if e != x]
json.dump({'bad': bad, 'n': len(rows)}, open(out, 'w'))
for b in bad[:30]:
    print([ts.f(v) for v in b[0][:3]], b[2], b[1], eng.ulp(b[2], b[1]))
