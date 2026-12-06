import ts, eng, json, random, math, subprocess, sys, hashlib, io, contextlib
from fractions import Fraction as Fr
from collections import Counter
with contextlib.redirect_stdout(io.StringIO()):
    from a5 import rn
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'
def run(fn, rows, binp):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
for name in ('n1.json', 'n1-rand.json'):
    d = json.load(open(name))
    rows = [tuple(r) for r in d['rows']]
    for lab, b in (('before', OLD), ('after', NEW)):
        en = run("NEGBINOM.DIST", rows, b)
        print(name, lab, sum(1 for e, x in zip(en, d['xl']) if e == x), 'of', len(rows))
def x87sub1(p): return float(rn(rn(1 - Fr(p), 64), 53))
random.seed(4401)
special = []
while len(special) < 300:
    p = math.exp(random.uniform(math.log(1e-9), math.log(0.2499)))
    for k in range(4096):
        q = p + k * math.ulp(p)
        if x87sub1(q) != 1.0 - q:
            special.append(q); break
rows = [(float(random.randint(1, 80)), float(random.randint(1, 40)), p, False) for p in special for i in range(8)]
e0 = run("NEGBINOM.DIST", rows, OLD); e1 = run("NEGBINOM.DIST", rows, NEW)
diff = [(r, a, b) for r, a, b in zip(rows, e0, e1) if a != b]
blob = json.dumps([[ts.h(v) for v in r[:3]] + [a, b] for r, a, b in diff]).encode()
print('fresh rows at 300 complement-midpoint p:', len(rows), 'forms differ on', len(diff), 'frozen sha256', hashlib.sha256(blob).hexdigest()[:16])
xl = ts.ask("NEGBINOM.DIST", [r for r, a, b in diff])
print('frozen separators: f64 complement', sum(1 for (r, a, b), x in zip(diff, xl) if a == x), ' x87 stored complement', sum(1 for (r, a, b), x in zip(diff, xl) if b == x), 'of', len(diff))
json.dump({'rows': [[ts.h(v) for v in r[:3]] + [False] for r, a, b in diff], 'xl': xl, 'before': [a for r, a, b in diff]}, open('n2-frozen.json', 'w'))
# legacy name, cumulative untouched: quick controls
rows3 = [(float(random.randint(1, 60)), float(random.randint(1, 30)), random.choice(special)) for i in range(600)]
xl3 = ts.ask("NEGBINOMDIST", rows3)
for lab, b in (('before', OLD), ('after', NEW)):
    en = run("NEGBINOMDIST", rows3, b)
    print('NEGBINOMDIST at the special p', lab, sum(1 for e, x in zip(en, xl3) if e == x), 'of', len(rows3))
rows4 = [(float(random.randint(1, 60)), float(random.randint(1, 30)), random.choice(special), True) for i in range(600)]
xl4 = ts.ask("NEGBINOM.DIST", rows4)
for lab, b in (('before', OLD), ('after', NEW)):
    en = run("NEGBINOM.DIST", rows4, b)
    print('NEGBINOM.DIST cumulative at the special p', lab, sum(1 for e, x in zip(en, xl4) if e == x), 'of', len(rows4))
import bank
d = json.load(open('n1.json'))
allrows = [(r, x, e) for r, x, e in zip(d['rows'], d['xl'], d['eng'])] + [(r + [False], x, a) for (r, a, b), x in zip([([ts.h(v) for v in rr[:3]], a, b) for rr, a, b in diff], xl)]
bank.write('NEGBINOM.DIST-mass-complement', 'NEGBINOM.DIST', 'fbl5/w n1.json n2-frozen.json (engine before = master 527162f76)', allrows,
           'NEGBINOM.DIST masses at probabilities whose complement is a 64-to-53-bit double-rounding case (dc-7me49, smart-fuzzer cluster F)')
