import sys, json, struct, random; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
import xl
from evalsel import run
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
fn, seed, N = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
rnd = random.Random(seed)
rows = [(rnd.uniform(0, 6), float(rnd.randint(1, 60))) for _ in range(N)]
ans = xl.ask(fn, [list(r) for r in rows], timeout=900)
xh = [hx(v) if isinstance(v, float) else str(v) for v in ans]
enc = [(hx(a), hx(b)) for a, b in rows]
o = run(enc, True, fn); n = run(enc, False, fn)
print(fn, 'old', sum(a == b for a, b in zip(o, xh)), 'new', sum(a == b for a, b in zip(n, xh)), 'of', N,
      'gained', sum(a != x and b == x for a, b, x in zip(o, n, xh)), 'lost', sum(a == x and b != x for a, b, x in zip(o, n, xh)))
