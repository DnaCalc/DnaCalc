import ts, eng, json
from collections import Counter
fr = json.load(open('b2-frozen.json'))
rows = [(r[0], r[1], r[2], True) for r in fr]
xl = ts.ask("BETA.DIST", rows)
m0 = sum(1 for r, x in zip(fr, xl) if r[3] == x); m1 = sum(1 for r, x in zip(fr, xl) if r[4] == x)
print('frozen separators: V0 (binary64 twice)', m0, ' V1 (register, one store)', m1, 'of', len(fr))
print('V1 residual ulps', Counter(eng.ulp(r[4], x) for r, x in zip(fr, xl) if r[4] != x))
print('V0 ulps', sorted(Counter(eng.ulp(r[3], x) for r, x in zip(fr, xl)).items()))
json.dump({'rows': fr, 'xl': xl}, open('b3-reply.json', 'w'))
import math
for r, x in zip(fr, xl):
    if r[4] != x:
        print([ts.f(v) for v in r[:3]], r[3], r[4], x)
