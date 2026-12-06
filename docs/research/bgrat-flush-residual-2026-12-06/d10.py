import sys
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib")
from d2 import intervals
for fn in sys.argv[1:]:
    d, res = intervals(fn)
    n = len(res); empty = sum(1 for lo, hi, ms, g in res if lo >= hi)
    inside = sum(1 for lo, hi, ms, g in res if lo <= 0 < hi)
    need = [(lo if lo > 0 else -hi) for lo, hi, ms, g in res if lo < hi and not (lo <= 0 < hi)]
    hist = [0] * 6
    for v in need: hist[min(5, int(v * 4 + 0.5))] += 1
    print('%-16s runs %4d  consistent with zero offset %4d (%.1f%%)  empty %d  needed-offset hist %s' % (fn, n, inside, 100.0 * inside / n, empty, hist))
