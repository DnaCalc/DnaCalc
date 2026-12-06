import ts, eng, json, random, math, subprocess, sys
from collections import Counter, defaultdict
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def cmp(e, x):
    if x.startswith('e:') or e.startswith('E:'):
        return 'same-err' if (x.startswith('e:') and e.startswith('E:') and x[2:].strip('#!/0').lower()[:3] == e[2:].lower()[:3]) else 'err:%s|%s' % (x, e[:12])
    return eng.ulp(e, x)
random.seed(int(sys.argv[1]) if len(sys.argv) > 1 else 1)
sets = {}
rows = []
for i in range(20000):
    n = random.randint(2, 400); s = random.randint(0, n - 1); p = random.uniform(0.3, 0.5)
    rows.append((float(n), p, float(s), float(n - 1)))
sets['E: s2=n-1, p 0.3..0.5'] = rows
rows = []
for i in range(20000):
    n = random.randint(2, 2000); p = math.exp(random.uniform(math.log(1e-4), math.log(0.999)))
    s = min(n - 1, max(0, int(n * p + random.uniform(0, 12) * math.sqrt(n * p * (1 - p)) + 1)))
    rows.append((float(n), p, float(s), float(n - 1)))
sets['D: s2=n-1, upper tail'] = rows
rows = []
for i in range(40000):
    n = random.randint(2, 3000); p = random.uniform(0.001, 0.999)
    s = random.randint(0, n); s2 = random.randint(s, n)
    rows.append((float(n), p, float(s), float(s2)))
sets['random'] = rows
out = {}
for name, rows in sets.items():
    xl = ts.ask("BINOM.DIST.RANGE", rows, chunk=20000)
    en = run("BINOM.DIST.RANGE", rows)
    c = Counter()
    bad = []
    for r, e, x in zip(rows, en, xl):
        k = cmp(e, x)
        if k == 0 or k == 'same-err': c['ok'] += 1; continue
        c[k if isinstance(k, str) else ('1' if abs(k) == 1 else ('2-4' if abs(k) <= 4 else '>4'))] += 1
        bad.append(([ts.h(v) for v in r], x, e))
    print(name, len(rows), dict(c))
    out[name] = bad
    for b in bad[:6]: print('   ', [ts.f(v) for v in b[0]], 'xl', b[1], 'eng', b[2])
json.dump(out, open('r1.json', 'w'))
