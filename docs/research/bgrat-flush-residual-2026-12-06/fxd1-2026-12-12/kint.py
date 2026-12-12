"""For asked rows: which shifts k of the stored correction (in its ulps) reproduce Excel's answer."""
import sys, json, struct, math, collections
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from fractions import Fraction as Fr
from rnd import rn53, rn64
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def step(x, k):
    i = struct.unpack('<q', struct.pack('<d', x))[0]
    if x < 0: i = -(i & 0x7fffffffffffffff)
    i += k
    if i < 0: i = (-i) | (1 << 63)
    return struct.unpack('<d', struct.pack('<Q', i & 0xffffffffffffffff))[0]
def kset(r, K=8):
    q, cs = fh(r['q']), fh(r['cs']); R = fh(r['xl'])
    return [k for k in range(-K, K + 1) if float(rn53(rn64(Fr(q) + Fr(step(cs, k))))) == R]
if __name__ == '__main__':
    S = [r for fn in sys.argv[1:] for r in json.load(open(fn)) if 'xl' in r]
    c = collections.Counter(); bad = []
    for r in S:
        ks = kset(r)
        if not ks: c['none'] += 1; continue
        lo, hi = min(ks), max(ks)
        if 0 in ks: c['ok'] += 1
        else: c['k>0' if lo > 0 else 'k<0'] += 1; bad.append((r, lo, hi))
    print(dict(c), 'of', len(S))
