"""Pairwise test: do two runs that share x (A), nu (B) or the stored z (C) agree on their offset more often than two unrelated runs?"""
import sys, json, random, struct, itertools
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
from d2 import intervals
from collections import defaultdict
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
for fn, label in (('d11-A.json', 'same x'), ('d11-B.json', 'same nu and a'), ('d14-C.json', 'same stored z')):
    d, res = intervals(fn)
    runs = [(lo, hi, e[5]) for (lo, hi, ms, g), e in zip(res, d['edges']) if lo < hi]
    by = defaultdict(list)
    for lo, hi, g in runs: by[g].append((lo, hi))
    same = [0, 0]
    for g, iv in by.items():
        for a, b in itertools.combinations(iv, 2):
            same[1] += 1; same[0] += max(a[0], b[0]) < min(a[1], b[1])
    random.seed(1); other = [0, 0]
    for t in range(200000):
        a, b = random.sample(runs, 2)
        if a[2] == b[2]: continue
        other[1] += 1; other[0] += max(a[0], b[0]) < min(a[1], b[1])
    # the same with tightened intervals: only pairs where both intervals are narrower than 1.5 units
    ns = [0, 0]; no = [0, 0]
    for g, iv in by.items():
        for a, b in itertools.combinations([i for i in iv if i[1] - i[0] < 1.5], 2):
            ns[1] += 1; ns[0] += max(a[0], b[0]) < min(a[1], b[1])
    nar = [r for r in runs if r[1] - r[0] < 1.5]
    for t in range(200000):
        a, b = random.sample(nar, 2)
        if a[2] == b[2]: continue
        no[1] += 1; no[0] += max(a[0], b[0]) < min(a[1], b[1])
    import math
    p1, p2 = same[0] / same[1], other[0] / other[1]
    se = math.sqrt(p2 * (1 - p2) / same[1])
    print('%-14s pairs in a group agree %.4f (%d pairs), unrelated pairs %.4f; z-score %+.1f | narrow intervals only: %.4f (%d pairs) vs %.4f' % (
        label, p1, same[1], p2, (p1 - p2) / se, ns[0] / max(1, ns[1]), ns[1], no[0] / max(1, no[1])))
