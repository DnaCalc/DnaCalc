import sys, json, struct, subprocess, random; sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
mp.mp.prec = 160
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
def u(v): return struct.unpack('<q', struct.pack('<d', v))[0]
rnd = random.Random(int(sys.argv[1]) if len(sys.argv) > 1 else 1)
rows = []
for _ in range(400):
    a = rnd.choice([0.5, 0.5, rnd.uniform(0.05, 0.95)])
    b = 10 ** rnd.uniform(1.5, 7)
    bx = 10 ** rnd.uniform(-12, -3)
    x = bx / b
    rows.append((x, a, b))
inp = ''.join('BETA.DIST\t%s\n' % json.dumps([hx(x), hx(a), hx(b), True]) for x, a, b in rows)
out = subprocess.run([P], input=inp, capture_output=True, text=True).stdout.split('\n')
import collections
errs = []
for (x, a, b), o in zip(rows, out):
    v = struct.unpack('>d', bytes.fromhex(o[2:]))[0]
    ex = mp.betainc(a, b, 0, mp.mpf(x), regularized=True)
    e = float(ex); d = u(v) - u(e)
    errs.append((d, a, b, x))
c = collections.Counter(min(max(d, -6), 6) for d, *_ in errs)
print('ulp error vs exact (ours - exact):', sorted(c.items()))
for lab, sel in (('a=0.5', lambda r: r[1] == 0.5), ('other a', lambda r: r[1] != 0.5)):
    s = [r[0] for r in errs if sel(r)]; print(lab, 'n', len(s), 'mean %.2f' % (sum(s) / len(s)), 'abs<=1: %d' % sum(abs(d) <= 1 for d in s))
big = sorted(errs, key=lambda r: -abs(r[0]))[:6]
for r in big: print('  ', r)
