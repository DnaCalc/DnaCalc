"""x87-style helpers on Fractions: every operation rounds to 64 bits, a store rounds the 64-bit value to binary64."""
import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from rnd import rn53, rn64
from hyp import EXP
def add(a, b): return rn64(a + b)
def sub(a, b): return rn64(a - b)
def mul(a, b): return rn64(a * b)
def div(a, b): return rn64(a / b)
def st(v): return rn53(v)
def expx(x): return rn64(EXP(x))
def exps(x): return rn53(rn64(EXP(x)))
def comp(start, terms, ordered=True):
    """Excel's compensated exponential pieces: stored running difference, per-step stored dropped parts."""
    s = start; drops = []
    for t in terms:
        nxt = st(sub(s, t))
        if not ordered or abs(s) >= abs(t): drop = st(sub(sub(s, nxt), t))
        else: drop = st(add(sub(-t, nxt), s))
        drops.append(drop); s = nxt
    return s, drops
