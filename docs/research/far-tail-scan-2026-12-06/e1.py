import json, os, ts, eng, subprocess
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'
d = json.load(open(os.path.expanduser('~/codex-runs/eb7/BINOM.DIST-excel.json')))
rows = []
for inp in d['inputs']:
    k, n, p, c = [ts.f(x['bits']) for x in inp]
    rows.append((k, n, p, bool(c)))
old = [r['bits'] if r['type'] == 'number' else 'e' for r in d['rows']]
xl = ts.ask("BINOM.DIST", rows)
text = '\n'.join('BINOM.DIST ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
en = subprocess.run([NEW], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
print('Excel 20625 equals the 20527 reading on', sum(1 for a, b in zip(xl, old) if a == b), 'of', len(rows))
c = Counter(eng.ulp(e, x) for e, x in zip(en, xl))
print('engine now vs Excel now:', c[0], 'of', len(rows), {k: v for k, v in sorted(c.items()) if k != 0})
for r, e, x in zip(rows, en, xl):
    if e != x: print(r, e, x, eng.ulp(e, x))
json.dump({'rows': [[ts.h(v) for v in r[:3]] + [r[3]] for r in rows], 'xl': xl, 'eng': en}, open('e1.json', 'w'))
