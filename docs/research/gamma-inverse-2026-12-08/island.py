import sys, json, math, random, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
random.seed(181)
rows = []
for k in range(4000):
    a = 10 ** random.uniform(-3, math.log10(0.06))
    lo = math.exp(-a / 0.62)
    # p across and around the island: from well below the lower edge to near 1
    p = random.choice([lo * (1 - 10 ** random.uniform(-6, -1)), lo + (1 - lo) * random.random(), 1 - 10 ** random.uniform(-16, -2)])
    p = min(max(p, 1e-300), math.nextafter(1.0, 0))
    rows.append([p, a, random.choice([1, 2, 0.5])])
xl, pend = ts.ask('GAMMA.INV', rows, timeout=1500); en = eng.eng('GAMMA.INV', rows)
c = collections.Counter(); diffs = []
for r, x, e in zip(rows, xl, en):
    kx = 'NUM' if x == 'e:#NUM!' else ('num' if not x.startswith('e') else x)
    ke = 'NUM' if e == 'e:#NUM!' else ('num' if not e.startswith('e') else e)
    c[(kx, ke)] += 1
    if x != e: diffs.append((r, x, e))
print(c)
print('differ', len(diffs))
for d in diffs[:12]: print(d)
json.dump(dict(rows=rows, excel=xl, engine=en, build=ts.builds(pend)[0]), open('island.json', 'w'))
