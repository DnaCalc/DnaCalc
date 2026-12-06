import sys, json, random
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from d2 import intervals
from collections import defaultdict
for fn in sys.argv[1:]:
    d, res = intervals(fn)
    runs = [(lo, hi, e[5]) for (lo, hi, ms, g), e in zip(res, d['edges']) if lo < hi]
    def groups_ok(assign):
        by = defaultdict(list)
        for (lo, hi, _), g in zip(runs, assign): by[g].append((lo, hi))
        ok = 0; n = 0; sizes = 0
        for g, iv in by.items():
            if len(iv) < 3: continue
            n += 1; sizes += len(iv)
            if max(i[0] for i in iv) < min(i[1] for i in iv): ok += 1
        return ok, n, sizes
    real = groups_ok([r[2] for r in runs])
    random.seed(5); sh = []
    for t in range(200):
        a = [r[2] for r in runs]; random.shuffle(a); sh.append(groups_ok(a)[0])
    inside = sum(1 for lo, hi, g in runs if lo <= 0 < hi)
    print('%s: runs %d, consistent with zero %d; groups (>=3 runs) with one common offset: %d of %d (mean group size %.1f); shuffled groups: mean %.1f, max %d' % (
        fn, len(runs), inside, real[0], real[1], real[2] / max(1, real[1]), sum(sh) / len(sh), max(sh)))
