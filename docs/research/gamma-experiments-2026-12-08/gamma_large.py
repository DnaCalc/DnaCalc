import sys, json, struct, collections
sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
centers = [fb(0x4057c7094d411649), fb(0xc057c7094d411649), fb(0xc045285c84c333b0), fb(0x4045285c84c333b0)]
rows, labels = [], []
for c in centers:
    for j in range(-256, 256):
        rows.append([fb(bits(c) + j)]); labels.append(c)
# a coarse sweep over (20, 171) and (-171, -20)
import random
random.seed(9)
for k in range(2048):
    x = random.uniform(20, 171); rows.append([x]); labels.append('sweep+')
    rows.append([-x]); labels.append('sweep-')
xl, p = ts.ask('GAMMA', rows, timeout=1800)
en = eng.eng('GAMMA', rows)
c = collections.Counter(); n = collections.Counter()
def ulp(a, b):
    try: return abs(int(a, 16) - int(b, 16))
    except ValueError: return None
dif = []
for l, r, a, b in zip(labels, rows, xl, en):
    n[str(l)] += 1
    if a != b: c[str(l)] += 1; dif.append((ts.h(r[0]), a, b, ulp(a, b)))
for k in n: print(k, n[k], 'differ', c[k])
print(collections.Counter(d[3] for d in dif))
json.dump(dict(rows=[ts.h(r[0]) for r in rows], excel=xl, engine=en, build=ts.builds(p)[0]), open('gamma_large.json', 'w'))
for d in dif[:12]: print(d)
