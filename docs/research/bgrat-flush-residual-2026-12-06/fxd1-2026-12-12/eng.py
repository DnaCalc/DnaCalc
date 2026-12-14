"""Debug-probe runner: rows of (x, a, b) floats -> list of dicts (result, BGQ, BG, LB fields)."""
import json, subprocess, struct
from fractions import Fraction as Fr
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
def hx(x): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', x))[0]
def fd(h): return struct.unpack('>d', bytes.fromhex(h[-16:]))[0]
def ext(h):
    b = bytes.fromhex(h); se = int.from_bytes(b[:2], 'big'); m = int.from_bytes(b[2:], 'big')
    s = -1 if se & 0x8000 else 1; e = se & 0x7fff
    if e == 0 and m == 0: return Fr(0)
    return s * Fr(m) * Fr(2) ** (e - 16383 - 63)
def run(rows, fn='BETADIST'):
    inp = ''.join('%s\t%s\n' % (fn, json.dumps([hx(v) for v in r])) for r in rows)
    p = subprocess.run([PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
    recs = []; cur = {}
    for l in p.stderr.split('\n'):
        if l.startswith('ROW '): cur['res'] = l[4:]; recs.append(cur); cur = {}
        elif l.startswith('LB '): cur.update(('lb_' + k, v) for k, v in (kv.split('=') for kv in l[3:].split()))
        elif l.startswith('BGQ '): cur.update(kv.split('=') for kv in l[4:].split()); cur['bgq'] = 1
        elif l.startswith('BG '): cur.update(kv.split('=') for kv in l[3:].split()); cur['bg'] = 1
    assert len(recs) == len(rows), (len(recs), len(rows))
    return recs
