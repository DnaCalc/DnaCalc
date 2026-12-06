"""Touchstone helper for lane fbl5: ask(function, rows) with rows as lists of floats/bools/hex strings."""
import sys, struct, json, os
sys_path_added = True
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '/home/koderbot/projects/DnaCalc/DnaCalc-fl1/tools/excel-service')
os.environ.setdefault('DNACALC_LANE', 'fbl5')
from touchstone import client

def h(x):
    if isinstance(x, str):
        return x
    return struct.pack('>d', float(x)).hex()

def f(hx):
    return struct.unpack('>d', bytes.fromhex(hx))[0]

_conn = None
def conn():
    global _conn
    if _conn is None:
        _conn = client.Connection.open(name='fbl5')
    return _conn

def ask(function, rows, kinds=None, timeout=600, chunk=4000):
    """rows: list of arg lists. numbers -> 'n' hex, bool -> 'B'. Returns list of (ty, v)."""
    out = []
    for s in range(0, len(rows), chunk):
        part = rows[s:s+chunk]
        k = kinds or ','.join('B' if isinstance(a, bool) else 'n' for a in part[0])
        v = []
        for r in part:
            for a in r:
                v.append(a if isinstance(a, bool) else h(a))
        g = {"f": function, "k": k, "n": len(part), "v": v, "o": 0}
        p = conn().submit_groups([g])
        tys, vals = p.raw(timeout=timeout)
        for t, v in zip(tys, vals):
            out.append(v if t == 'n' else t + ':' + str(v))
    return out
