"""Run rows [x,a,b] (hex) through the fxd1 debug probe as BETADIST; return outputs and per-row dict of BG/BGQ fields."""
import json, subprocess, struct
from fractions import Fraction as Fr
PROBE = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
def ext(h):
    b = bytes.fromhex(h); se = int.from_bytes(b[:2], 'big'); m = int.from_bytes(b[2:], 'big')
    s = -1 if se & 0x8000 else 1; e = se & 0x7fff
    if e == 0 and m == 0: return Fr(0)
    return s * Fr(m) * Fr(2) ** (e - 16383 - 63)
def dbl(h): return Fr(struct.unpack('>d', bytes.fromhex(h))[0])
def run(rows, fn='BETADIST'):
    out = []; dbg = []
    # one process, but rows separated: use a marker row of a cheap function to align
    inp = ''.join('%s\t%s\nABS\t["0x3ff0000000000000"]\n' % (fn, json.dumps(['0x' + c for c in r[:3]])) for r in rows)
    p = subprocess.run([PROBE], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1'})
    o = p.stdout.split('\n')
    out = [o[2 * i] for i in range(len(rows))]
    # stderr: lines in order; can't align with stdout directly, so require one BGQ+BG per row
    cur = {}; recs = []; lb = {}
    for l in p.stderr.split('\n'):
        if l.startswith('LB '): lb = dict(('lb_' + k, v) for k, v in (kv.split('=') for kv in l[3:].split()))
        elif l.startswith('BGQ '): cur = dict(kv.split('=') for kv in l[4:].split())
        elif l.startswith('BG '): cur.update(dict(kv.split('=') for kv in l[3:].split())); cur.update(lb); recs.append(cur); cur = {}
    return out, recs
