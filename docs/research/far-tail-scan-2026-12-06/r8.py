import ts, eng, subprocess, json, random, math
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new3.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
p = ts.f('3fc467a38da6b62c'); n = 396.0
rows = [(n, p, float(s), float(s2)) for s in range(376, 396) for s2 in sorted({s + 1, s + 2, s + 5, 394, 395, 396}) if s < s2 <= 396]
xl = ts.ask("BINOM.DIST.RANGE", rows)
en = run("BINOM.DIST.RANGE", rows)
mass = {k: ts.f(v) for k, v in zip(range(370, 397), run("BINOM.DIST", [(float(k), n, p, False) for k in range(370, 397)]))}
up = {k: ts.f(v) for k, v in zip(range(370, 396), run("BETA.DIST", [(p, float(k + 1), n - k, True) for k in range(370, 396)]))}
def summ(s, s2):
    t = 0.0
    for k in range(int(s), int(s2) + 1): t += mass[k]
    return t
c = Counter()
for r, x, e in zip(rows, xl, en):
    s, s2 = int(r[2]), int(r[3])
    sm = ts.h(summ(s, s2))
    dif = up[s - 1] - (up[s2] if s2 < 396 else 0.0)
    kind = 'eng ok' if e == x else ('sum of masses' if sm == x else ('sum within %s ulp' % abs(eng.ulp(sm, x)) if not x.startswith('e') and abs(eng.ulp(sm, x)) <= 4 else 'other'))
    c[(kind, 'up(s-1)=0' if up[s - 1] == 0 else 'up(s-1)>0', 'up(s2)=0' if (s2 == 396 or up[s2] == 0) else 'up(s2)>0')] += 1
    if kind == 'other' and len([1 for k in c if k[0] == 'other']) < 6:
        print('   other: s=%d s2=%d xl=%s eng=%s sum=%s' % (s, s2, x, e, sm))
for k, v in sorted(c.items()): print(k, v)
json.dump({'rows': [[ts.h(v) for v in r] for r in rows], 'xl': xl, 'eng': en}, open('r8.json', 'w'))
