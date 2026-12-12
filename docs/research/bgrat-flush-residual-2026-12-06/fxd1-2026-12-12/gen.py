"""Finite-regime tie instrument: random direct-bgrat rows, keep those whose q + st(corr) is within D ulps of corr from a result midpoint.
usage: gen.py SEED N OUT.json [D]"""
import sys, json, random, struct, subprocess, math
from fractions import Fraction as Fr
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from rnd import rn53, rn64
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
def hx(x): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]
def fh(h): return struct.unpack('>d', bytes.fromhex(h))[0]
def ulp(x):
    x = abs(x); m, e = math.frexp(x); return math.ldexp(1.0, e - 53)
seed, N, out = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
D = float(sys.argv[4]) if len(sys.argv) > 4 else 3.5
rnd = random.Random(seed)
rows = []
for _ in range(N):
    x = rnd.uniform(0.715, 0.985); a = math.exp(rnd.uniform(math.log(16), math.log(4000))); b = rnd.uniform(0.02, 0.98)
    rows.append((x, a, b))
sel = []; arm = 0
for s in range(0, N, 50000):
    part = rows[s:s + 50000]
    inp = ''.join('BETADIST\t%s\n' % json.dumps([hx(v) for v in r]) for r in part)
    p = subprocess.run([PROBE], input=inp, capture_output=True, text=True, env={'FXD1_T': '1'})
    cur = None; k = 0
    for l in p.stderr.split('\n'):
        if l.startswith('BT '): cur = l[3:].split()
        elif l.startswith('ROW '):
            res = l[4:]; r = part[k]; k += 1
            if cur and cur[2] == '0000000000000000' and cur[3] == '0' and res.startswith('0x'):
                arm += 1
                q, cs = fh(cur[0]), fh(cur[1]); R = fh(res[2:])
                S = Fr(q) + Fr(cs)
                if Fr(R) != rn53(rn64(S)): print('sanity', r, res); cur = None; continue
                u = Fr(ulp(R)); lo = Fr(R) - u / 2 if S < Fr(R) else Fr(R) + u / 2
                # binade edge: below a power of two the lower spacing halves
                if S < Fr(R) and R == 2.0 ** math.frexp(R)[1] / 2: lo = Fr(R) - u / 4
                delta = float((S - lo) / Fr(ulp(cs)))
                if abs(delta) <= D:
                    sel.append({'x': hx(r[0]), 'a': hx(r[1]), 'b': hx(r[2]), 'q': hx(q), 'cs': hx(cs), 'res': res, 'delta': delta})
            cur = None
    assert k == len(part)
json.dump(sel, open(out, 'w'))
print('rows', N, 'direct arm finite', arm, 'near ties', len(sel))
