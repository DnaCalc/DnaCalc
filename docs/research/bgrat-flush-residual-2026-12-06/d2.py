"""Per-run offset intervals: what constant shift (units of 2^-1074) of the engine's correction reproduces Excel's flush pattern."""
import json, ts, subprocess, os, sys
from fractions import Fraction as Fr
def ext(hx):
    v = int(hx, 16); se = v >> 64; m = v & ((1 << 64) - 1)
    s = -1 if se & 0x8000 else 1; e = se & 0x7fff
    return s * Fr(m) * Fr(2) ** (e - 16383 - 63)
def run_dbg(rows, binp='/home/koderbot/codex-runs/fbl5/w/fbl5_probe_dbg.bin', env=None):
    text = '\n'.join('BETA.DIST ' + ' '.join(r[:3]) + ' T' for r in rows) + '\n'
    e = dict(os.environ); e['FBL5_DBG'] = '1'; e.update(env or {})
    p = subprocess.run([binp], input=text, capture_output=True, text=True, env=e)
    out = p.stdout.split('\n')[:len(rows)]
    dbg = [dict(kv.split('=') for kv in ln.split()[1:]) for ln in p.stderr.split('\n') if ln.startswith('BG ')]
    return out, dbg
U = Fr(2) ** -1074
THR = Fr(2) ** -1022 - U / 2
def intervals(fn="d1.json", env=None, K=None):
    d = json.load(open(fn))
    out, dbg = run_dbg(d['rows'], env=env)
    assert len(dbg) == len(d['rows']), (len(dbg), len(d['rows']))
    res = []
    W = 2 * d.get('K', 20) + 1
    for i in range(len(d['rows']) // W):
        lo, hi = Fr(-10**9), Fr(10**9)
        ms = []
        for k in range(W):
            j = i * W + k
            m = (abs(ext(dbg[j]['corr'])) - THR) / U
            ms.append(float(m))
            if d['xl'][j] != '0000000000000000': lo = max(lo, -m)
            else: hi = min(hi, -m)
        res.append((float(lo), float(hi), ms, dbg[i * W + W // 2]))
    return d, res
if __name__ == '__main__':
    d, res = intervals(sys.argv[1] if len(sys.argv) > 1 else 'd1.json')
    ok = 0
    for i, (lo, hi, ms, g) in enumerate(res):
        e = d['edges'][i]
        inside = lo <= 0 < hi
        ok += inside
        print('x=%.4f a=%9.1f b=%.4f  delta in [%+7.2f, %+7.2f) %s %s' % (e[0], e[1], e[2], lo, hi, '' if inside else '<-- engine outside', '' if lo < hi else 'EMPTY'))
    print('runs consistent with zero offset:', ok, 'of', len(res))
