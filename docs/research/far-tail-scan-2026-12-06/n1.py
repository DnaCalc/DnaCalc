import ts, eng, json, random, math, subprocess, sys
from fractions import Fraction as Fr
from collections import Counter
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
from a5 import rn
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def x87sub1(p): return float(rn(rn(1 - Fr(p), 64), 53))
random.seed(77)
special = [0.000222]
while len(special) < 60:
    p = math.exp(random.uniform(math.log(1e-7), math.log(0.24)))
    # nudge p over a window of doubles to find a complement midpoint case
    for k in range(4096):
        q = p + k * math.ulp(p)
        if x87sub1(q) != 1.0 - q:
            special.append(q); break
print('special p found', len(special), special[:5])
rows = [(float(f), float(s), p, False) for p in special for s in (1, 2, 3, 5, 8) for f in (1, 2, 5, 12, 31)]
xl = ts.ask("NEGBINOM.DIST", rows)
en = run("NEGBINOM.DIST", rows)
c = Counter(eng.ulp(e, x) for e, x in zip(en, xl))
print('NEGBINOM.DIST masses at complement midpoints: match', c[0], 'of', len(rows), sorted((k, v) for k, v in c.items() if k != 0)[:30])
json.dump({'rows': [[ts.h(v) for v in r[:3]] + [False] for r in rows], 'xl': xl, 'eng': en, 'special': special}, open('n1.json', 'w'))
# controls: random p
random.seed(78)
rows2 = [(float(random.randint(1, 60)), float(random.randint(1, 30)), random.uniform(0.0001, 0.9999), False) for i in range(6000)]
xl2 = ts.ask("NEGBINOM.DIST", rows2)
en2 = run("NEGBINOM.DIST", rows2)
c2 = Counter(eng.ulp(e, x) for e, x in zip(en2, xl2))
print('NEGBINOM.DIST masses, random p: match', c2[0], 'of', len(rows2), sorted((k, v) for k, v in c2.items() if k != 0)[:30])
json.dump({'rows': [[ts.h(v) for v in r[:3]] + [False] for r in rows2], 'xl': xl2, 'eng': en2}, open('n1-rand.json', 'w'))
