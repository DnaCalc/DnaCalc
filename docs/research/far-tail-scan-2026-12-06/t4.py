import ts, eng, json, random, math, subprocess, sys
from collections import Counter, defaultdict
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new6.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
random.seed(21)
rows = [(math.exp(random.uniform(math.log(5), math.log(1e4))), float(random.randint(1, 60))) for i in range(60000)]
xl = ts.ask("T.DIST.2T", rows[:200]) + ts.ask("T.DIST.2T", rows[200:], chunk=20000)
en = run("T.DIST.2T", rows)
bad = [(r, x, e) for r, x, e in zip(rows, xl, en) if e != x and len(x) == 16 and len(e) == 16]
print('T.DIST.2T far tails, df 1..60: differ', len(bad), 'of', len(rows))
c = Counter()
for r, x, e in bad:
    u = abs(eng.ulp(e, x)); c['1' if u == 1 else ('2-4' if u <= 4 else '5+')] += 1
print(dict(c))
big = [(r, x, e, eng.ulp(e, x)) for r, x, e in bad if abs(eng.ulp(e, x)) > 4]
for r, x, e, u in big[:25]:
    z = r[1] / (r[1] + r[0] ** 2)
    print('  t=%.6g df=%d z=%.3e  xl %s (%.3e) ulp %+d' % (r[0], r[1], z, x, ts.f(x), u))
json.dump([([eng.h(v) for v in r], x, e) for r, x, e in bad], open('t4.json', 'w'))
