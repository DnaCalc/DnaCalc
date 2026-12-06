import ts, eng, json, random, math, subprocess, sys
from collections import Counter
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new3.bin'
def run(fn, rows, binp):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
random.seed(515)
rows = []
while len(rows) < 300000:
    s = int(math.exp(random.uniform(math.log(500), math.log(2e7))))
    p = random.uniform(0.02, 0.98)
    mean = s * (1 - p) / p; sd = math.sqrt(s * (1 - p)) / p
    f = round(mean + random.uniform(-3, 3) * sd)
    if f >= 1: rows.append((float(f), float(s), p, random.random() < 0.15))
xl = ts.ask("NEGBINOM.DIST", rows, chunk=20000)
for lab, b in (('before the complement fix', OLD), ('now', NEW)):
    en = run("NEGBINOM.DIST", rows, b)
    c = Counter()
    for r, e, x in zip(rows, en, xl):
        if e == x: continue
        u = eng.ulp(e, x)
        c[('cum ' if r[3] else 'mass ') + ('1-3 ulp' if u is not None and abs(u) <= 3 else '4+ ulp')] += 1
    print(lab, 'match', sum(1 for e, x in zip(en, xl) if e == x), 'of', len(rows), dict(c))
bad = [([ts.h(v) for v in r[:3]] + [r[3]], x, e) for r, e, x in zip(rows, en, xl) if e != x]
json.dump(bad, open('n3-bad.json', 'w'))
import bank
bank.write('NEGBINOM.DIST-large-counts-intel', 'NEGBINOM.DIST', 'fbl5/w n3: 300,000 rows near the mode, s 500..2e7; engine = master 4fcc9c6e3 with hardware x87 on Intel Haswell', bad,
           'NEGBINOM.DIST near the mode at large counts where the engine on Intel hardware x87 differs from Excel (AMD)')
