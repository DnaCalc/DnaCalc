import ts, eng, json, subprocess, sys
from collections import Counter
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new3.bin'
def run(fn, rows, binp):
    text = '\n'.join(fn + ' ' + ' '.join(r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def same(e, x):
    if x.startswith('e:'): return e.startswith('E:') and ('Div0' in e) == (x == 'e:#DIV/0!') and ('Num' in e) == (x == 'e:#NUM!')
    return e == x
tot = {'before': [0, 0], 'after': [0, 0]}
keep = []
for fn in ('r2.json', 'r3.json', 'r4.json'):
    d = json.load(open(fn))
    for lab, b in (('before', OLD), ('after', NEW)):
        en = run("BINOM.DIST.RANGE", d['rows'], b)
        ok = sum(1 for e, x in zip(en, d['xl']) if same(e, x))
        bad = Counter()
        for e, x in zip(en, d['xl']):
            if not same(e, x):
                bad['xl %s / eng %s' % ('DIV0' if x == 'e:#DIV/0!' else ('num' if not x.startswith('e:') else x), 'err' if e.startswith('E:') else 'num')] += 1
        print(fn, lab, ok, 'of', len(en), dict(bad))
        tot[lab][0] += ok; tot[lab][1] += len(en)
        if lab == 'before': before = en
        else: keep.append((fn, d, before, en))
print('total', tot)
json.dump([(fn, [(r, x, b, a) for r, x, b, a in zip(d['rows'], d['xl'], before, en) if not same(b, x) or not same(a, x)]) for fn, d, before, en in keep], open('r5-diff.json', 'w'))
