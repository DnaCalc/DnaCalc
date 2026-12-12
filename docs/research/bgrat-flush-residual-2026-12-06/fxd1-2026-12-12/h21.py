import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
from rnd import rn53
for d in L:
    s, drops = comp(-d['z'], [d['lnnu'], d['lnbeta']]); v = exps(s)
    for x in drops: v = st(mul(v, exps(x)))
    d['T'] = v; d['S53'] = rn53(d['sno_x'])
facs = {'T': ('*', 'T'), 'N': ('*', 'num'), 'S': ('*', 'S53'), 'n1': ('*', 'nu'), 'n2': ('*', 'nu'), 'z': ('/', 'z')}
res = []; seen = set()
for perm in itertools.permutations(facs):
    key = tuple('n' if p in ('n1', 'n2') else p for p in perm)
    if key in seen or facs[perm[0]][0] == '/': continue
    seen.add(key)
    def f(d, perm=perm):
        acc = d[facs[perm[0]][1]]
        for p in perm[1:]:
            op, k = facs[p]; acc = rn53(acc * d[k]) if op == '*' else rn53(acc / d[k])
        return acc
    ok, _ = score(f, '', show=False); res.append((ok, ' '.join(key)))
res.sort(reverse=True)
for r in res[:8]: print(r)
print('programs', len(res))
