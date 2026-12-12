"""All product trees of {T1, num, s_no, nu, nu, 1/z} with every store pattern on internal nodes; score on the tie instrument."""
import sys, itertools; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from ld import D, score, st, LD
names = ['T1', 'num', 's', 'n', 'n', '/z']
def trees(items):
    items = tuple(items)
    if len(items) == 1: yield items[0]; return
    first, rest = items[0], items[1:]
    seen = set()
    for r in range(0, len(rest)):
        for comb in itertools.combinations(range(len(rest)), r):
            left = (first,) + tuple(rest[i] for i in comb); right = tuple(rest[i] for i in range(len(rest)) if i not in comb)
            for lt in trees(left):
                for rt in trees(right):
                    yield (lt, rt)
def label(t):
    return names[t] if isinstance(t, int) else '(' + label(t[0]) + '*' + label(t[1]) + ')'
def nodes(t):
    return 0 if isinstance(t, int) else 1 + nodes(t[0]) + nodes(t[1])
def ev(t, vals, mask, pos, root=True):
    """returns (value, is_inverse_z_leaf) ; mask bits consumed in post-order"""
    if isinstance(t, int):
        return vals[t], names[t] == '/z'
    lv, li = ev(t[0], vals, mask, pos, False); rv, ri = ev(t[1], vals, mask, pos, False)
    if ri: v = lv / rv
    elif li: v = rv / lv
    else: v = lv * rv
    if not root:
        if mask >> pos[0] & 1: v = st(v)
        pos[0] += 1
    return v, False
res = []
seen = set()
for s_stored in (0, 1):
    s = D['sno_x'] if not s_stored else st(D['sno_x'])
    vals = [D['T1'], D['num'], s, D['nu'], D['nu'], D['z']]
    for t in trees(range(6)):
        lab = label(t)
        if (lab, s_stored) in seen: continue
        seen.add((lab, s_stored))
        k = nodes(t) - 1
        for mask in range(2 ** k):
            v, _ = ev(t, vals, mask, [0])
            res.append((score(v), lab, s_stored, mask))
res.sort(reverse=True)
print('programs', len(res))
for r in res[:40]: print(r)
import pickle; pickle.dump(res, open('/tmp/fxd1_trees.pkl', 'wb'))
