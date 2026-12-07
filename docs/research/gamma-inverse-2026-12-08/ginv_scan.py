import sys, json, random, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
random.seed(18)
rows = []
for k in range(3000):
    a = 10 ** random.uniform(-3, 1)   # shapes 0.001 .. 10
    p = random.uniform(0.001, 0.999)
    rows.append([p, a, 1])
xl, p = ts.ask('GAMMA.INV', rows, timeout=1200); en = eng.eng('GAMMA.INV', rows)
import math
bins = collections.defaultdict(lambda: [0, 0, 0])
diffs = []
for r, a, b in zip(rows, xl, en):
    k = round(math.log10(r[1]) * 2) / 2
    bins[k][0] += 1
    if a != b:
        if a.startswith('e') or b.startswith('e'): bins[k][2] += 1
        else: bins[k][1] += 1
        diffs.append((r, a, b))
for k in sorted(bins): print('log10 a ~', k, 'n', bins[k][0], 'numeric diff', bins[k][1], 'error-class diff', bins[k][2])
json.dump(dict(rows=rows, excel=xl, engine=en), open('ginv_scan.json', 'w'))
print(len(diffs))
for d in diffs[:15]: print(d)
