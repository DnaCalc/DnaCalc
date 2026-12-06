"""Engine side: eng(function, rows) -> list of hex strings via the fbl5_probe example."""
import subprocess, struct, os
BIN = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe.bin'
def h(x):
    if isinstance(x, bool): return 'T' if x else 'F'
    if isinstance(x, str): return x
    return struct.pack('>d', float(x)).hex()
def eng(function, rows, env=None):
    text = '\n'.join(function + ' ' + ' '.join(h(a) for a in r) for r in rows) + '\n'
    e = dict(os.environ); e.setdefault('FBL5_V', '1'); e.update(env or {})
    out = subprocess.run([BIN], input=text, capture_output=True, text=True, env=e, check=True).stdout.split('\n')
    return out[:len(rows)]
def ulp(a, b):
    """signed distance a-b in ulps for hex strings of same-sign doubles"""
    try:
        ia, ib = int(a, 16), int(b, 16)
    except ValueError:
        return None
    def key(i): return i if i < 2**63 else -(i - 2**63)
    return key(ia) - key(ib)
