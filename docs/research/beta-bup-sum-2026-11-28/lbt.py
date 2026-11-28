"""lb1 lane tools: Excel asks with a persistent log, the Rust scratch probe, exact x87 emulation."""
import json, os, struct, subprocess, sys, time, hashlib
from fractions import Fraction

W = os.environ.get("LB1_WORK", os.path.expanduser("~/codex-runs/lb1/w/"))
REPO = os.environ.get("DNACALC_REPO", os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))))
sys.path.insert(0, REPO + "/tools/excel-service")


def b(x):
    return struct.pack(">d", x).hex()

def f(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]

def ulps(h1, h2):
    """signed distance h1 - h2 in units of last place (same-sign finite doubles)."""
    a = int(h1, 16); c = int(h2, 16)
    return a - c

LOG = W + "excel-asks.jsonl"
_cache = None

def _load():
    global _cache
    if _cache is None:
        _cache = {}
        if os.path.exists(LOG):
            for line in open(LOG):
                o = json.loads(line)
                _cache[(o["fn"], tuple(o["args"]))] = o["ans"]
    return _cache

def ask(fn, rows, chunk=20000):
    """rows: list of tuples of hex-bit strings (numbers). Returns list of answers: hex bits or 'E:<text>'."""
    c = _load()
    todo = []
    seen = set()
    for r in rows:
        k = (fn, tuple(r))
        if k not in c and k not in seen:
            seen.add(k); todo.append(tuple(r))
    if todo:
        from client import Client, number
        ex = Client()
        with open(LOG, "a") as lg:
            for i in range(0, len(todo), chunk):
                part = todo[i:i + chunk]
                rep = ex.ask(fn, [[number(x) for x in r] for r in part], echo_inputs=False)
                build = rep.get("excel_build"); env = rep.get("env_id")
                ts = time.strftime("%Y-%m-%dT%H:%M:%S+00:00", time.gmtime())
                for r, a in zip(part, rep["rows"]):
                    if a.get("type") == "number":
                        ans = a["bits"]
                    else:
                        ans = "E:" + json.dumps(a, sort_keys=True)
                    c[(fn, r)] = ans
                    lg.write(json.dumps({"fn": fn, "args": list(r), "ans": ans, "build": build, "env": env, "ts": ts}) + "\n")
    return [c[(fn, tuple(r))] for r in rows]

def rust(lines, tag="p"):
    """lines: list of 'cmd hex hex ...' strings. Returns list of lists of hex strings."""
    inp = W + f"{tag}.in"; outp = W + f"{tag}.out"
    open(inp, "w").write("\n".join(lines) + "\n")
    if os.path.exists(outp):
        os.remove(outp)
    r = subprocess.run([W + "run.sh", inp, outp], capture_output=True, text=True)
    if not os.path.exists(outp):
        raise RuntimeError(r.stdout + r.stderr)
    return [l.split() for l in open(outp)]

def freeze(name, obj):
    """Write a frozen prediction file and return its sha256."""
    p = W + f"frozen-{name}.json"
    s = json.dumps(obj, sort_keys=True)
    open(p, "w").write(s)
    return hashlib.sha256(s.encode()).hexdigest()

# ---------- exact x87 emulation over Fractions ----------
def rn(q, prec):
    """Round Fraction q to prec significant bits, nearest even. Returns Fraction."""
    if q == 0:
        return q
    s = -1 if q < 0 else 1
    q = abs(q)
    n, d = q.numerator, q.denominator
    e = n.bit_length() - d.bit_length()
    # want 2^(prec-1) <= q * 2^-sh < 2^prec
    sh = e - prec
    if sh >= 0:
        num, den = n, d << sh
    else:
        num, den = n << (-sh), d
    m, rem = divmod(num, den)
    while m >= (1 << prec):
        sh += 1
        if sh >= 0:
            num, den = n, d << sh
        else:
            num, den = n << (-sh), d
        m, rem = divmod(num, den)
    while m < (1 << (prec - 1)):
        sh -= 1
        if sh >= 0:
            num, den = n, d << sh
        else:
            num, den = n << (-sh), d
        m, rem = divmod(num, den)
    if 2 * rem > den or (2 * rem == den and (m & 1)):
        m += 1
    r = Fraction(m) * (Fraction(2) ** sh)
    return s * r

def X(q):
    return rn(q, 64)

def S(q):
    return rn(q, 53)

def F(h):
    """hex bits -> exact Fraction"""
    return Fraction(f(h))

def H(q):
    """Fraction (assumed exactly a double, or rounds to one) -> hex bits"""
    return b(float(S(q)))
