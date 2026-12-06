"""check2.py: checks of the gen2.py model (lane fsf2). Counts against the plan, at(i) against plain nested loops,
refusals, the dc-j9k.76 rows of round 1 re-created, timing. Usage: python3 check2.py"""
import time, glob, struct
from gen2 import *

EXPECT = {  # counts quoted in the plan (sections 3.1, 9.1, appendix A)
    "binom.dist/small-exhaustive": 4294290, "binom.dist/small-p-decimal": 1486448, "binom.dist/large-n-sampled": 4000000,
    "binom.dist/dyadic-p": 3122150, "binom.dist/uniform-control": 1000000, "binom.inv/small-exhaustive": 3164832,
    "binom.inv/exact-steps": 393258, "binom.dist.range/small-exhaustive": 1246340, "binom.dist.range/small-exhaustive-3": 86860,
    "negbinom.dist/small-exhaustive": 1664000, "negbinomdist/small-exhaustive": 832000, "edate/all-serials": 73050 * 49,
    "round/decimal-halves": 2000000}
B = {}
for f in sorted(glob.glob("recipes/*.gen")):
    for b in load(f): B[b.name] = b
bad = 0
for name, b in B.items():
    t0 = time.time(); n = len(b); t_len = time.time() - t0
    exp = EXPECT.get(name); ok = True; checked = 0
    for i, env in enumerate(b.space.seq()):                 # first 20,000 by plain loops against at(i)
        if i >= 20000: break
        ok &= all(b.args_of(env, c, i) == b.args(i, c) for c in range(len(b.calls))); checked += 1
    key = key_of("check2", name, 0); idx = [mulhi(mix(key, j), n) for j in range(2000)]
    t0 = time.time(); got = [b.args(i) for i in idx]; t_at = (time.time() - t0) / len(idx)
    if isinstance(b.space, Product):                        # the last index and the random ones by an independent route: count rows before
        p = b.space
        def rows_before_last():
            bound = {}
            for g in p.f:
                env = Env(b, bound); k = p.flen(p.f.index(g), env) - 1
                for nm in g: bound[nm] = b.axes[nm].nth(Env(b, bound), k)
            return Env(b, bound)
        ok &= b.args_of(rows_before_last(), 0, n - 1) == b.args(n - 1); checked += 1
    ok &= all(b.args(i) == g for i, g in zip(idx[:50], got[:50])); checked += 50     # at(i) is a pure function of i
    flag = "" if exp is None else ("  = plan" if exp == n else f"  PLAN SAYS {exp:,d}")
    bad += (not ok) + (exp is not None and exp != n)
    print(f"{name:38s} len {n:>10,d}{flag:10s} at==loops on {checked:>6,d}: {ok}  at() {t_at * 1e6:5.0f} us  len() {t_len * 1e3:6.1f} ms  tables {getattr(b.space, 'entries', 0)}")

# the rows round 1 measured for dc-j9k.76 (m9.py batch A), re-created from the recipe text
b = B["binom.dist/small-p-decimal"]; i = 0; same = True
for j in range(1, 489):
    p = float(f"{j}e-6")
    for n in range(1, 257):
        for k in sorted({0, 1, n // 4, n // 2, n - 1, n}):
            for cum in ("FALSE", "TRUE"):
                if i % 97 == 0 or i > 1486000:
                    same &= b.args(i) == [f"{f2b(float(k)):016x}", f"{f2b(float(n)):016x}", f"{f2b(p):016x}", cum]
                i += 1
print("small-p-decimal equals round 1's m9 rows (every 97th and the last 448):", same and i == len(b)); bad += not (same and i == len(b))

REFUSE = [  # (what, recipe body after 'gen 1', fragment of the expected message)
    ("unused independent axis", "batch t/a\n claim c\n call F(a)\n a = ints 1..3\n b = ints 1..2\n space a * b", "does not use axis b"),
    ("axis never used", "batch t/a\n claim c\n call F(a)\n a = ints 1..3\n b = ints 1..2\n space a", "never used"),
    ("negative zero", "batch t/a\n claim c\n call F(t)\n a = dec -0.3..0.3 step 0.3\n t = trunc(a)\n space a", "index 0: argument 1"),
    ("subnormal", "batch t/a\n claim c\n call F(t)\n a = pow2 -1022..-1021\n t = a / 4\n space a", "Value2 cannot carry"),
    ("infinity", "batch t/a\n claim c\n call F(t)\n a = pow2 1023..1023\n t = a * 2\n space a", "Value2 cannot carry"),
    ("zip of unequal lengths", "batch t/a\n claim c\n call F(a, b)\n a = ints 1..3\n b = ints 1..2\n space a & b", "have lengths"),
    ("random axis in a product", "batch t/a\n claim c\n call F(a)\n a = uniform 0..1\n space a", "no length"),
    ("later factor read by an earlier one", "batch t/a\n claim c\n call F(n, k)\n n = ints 1..3\n k = ints 0..n\n space k * n", "must be an earlier factor"),
    ("axis read before it is defined", "batch t/a\n claim c\n call F(k)\n k = ints 0..n\n n = ints 1..3\n space n * k", "not an earlier axis"),
    ("general power", "batch t/a\n claim c\n call F(k)\n n = ints 1..3\n k = n ^ 2\n space n", "unexpected"),
    ("exp is not in the language", "batch t/a\n claim c\n call F(k)\n n = ints 1..3\n k = exp(n)\n space n", "unknown function"),
    ("no claim", "batch t/a\n call F(n)\n n = ints 1..3\n space n", "no claim"),
    ("space does not bind a call axis", "batch t/a\n claim c\n call F(n, m)\n n = ints 1..3\n m = ints 1..2\n space n * m + n", "does not bind"),
    ("reserved axis name", "batch t/a\n claim c\n call F(step)\n step = ints 1..3\n space step", "cannot name an axis"),
    ("non-integer bound", "batch t/a\n claim c\n call F(n, k)\n n = dec 0.5..1.5 step 0.5\n k = ints 0..n\n space n * k", "not an integer"),
    ("exhaustive on sample", "batch t/a\n claim exhaustive and sampled\n call F(a)\n a = list 1\n space a + sample 2 of (a) seed 0", "exhaustive claim"),
    ("two strat axes", "batch t/a\n claim sampled\n call F(a,b)\n a = strat 0..1 in 2\n b = strat 0..1 in 3\n space sample 20 of (a,b) seed 0", "at most one strat"),
    ("pow2 upper bound", "batch t/a\n claim c\n call F(a)\n a = pow2 1024..1025\n space a", "pow2 exponent outside"),
    ("pow2 lower bound", "batch t/a\n claim c\n call F(a)\n a = pow2 -1023..0\n space a", "pow2 exponent outside"),
    ("nextup subnormal", "batch t/a\n claim c\n call F(x)\n a = list 2^-1022\n x = nextup(a / 4)\n space a", "Value2-exact centre"),
    ("nextdown minus zero", "batch t/a\n claim c\n call F(x)\n a = list -0\n x = nextdown(a)\n space a", "Value2-exact centre"),
    ("bad string escape", 'batch t/a\n claim c\n call F(a)\n a = list "\\u12xx"\n space a', "invalid string escape"),
    ("space overflow", "batch t/a\n claim c\n call F(a,b)\n a = ints 1..4294967296\n b = ints 1..4294967296\n space a * b", "exceeds u64"),
]
for what, body, frag in REFUSE:
    try:
        bs = parse("gen 1\n" + body)
        for x in bs:
            for i in range(len(x)): x.args(i)
        print(f"NOT REFUSED: {what}"); bad += 1
    except GenError as e:
        ok = frag in str(e); bad += not ok
        print(f"refused ({what}): {e}" + ("" if ok else "   <-- UNEXPECTED MESSAGE"))

b = B["binom.dist/small-exhaustive"]; n = len(b)             # timing
t0 = time.time(); m = 200000
for i in range(m): b.args(i)
t_seq = time.time() - t0
t0 = time.time(); c = 0
for env in b.space.seq():
    c += 1
    if c >= m: break
t_loops = time.time() - t0
print(f"small-exhaustive: at(i) over the first {m:,d}: {m / t_seq:,.0f} rows/s ({t_seq / m * 1e6:.1f} us each); plain loops {m / t_loops:,.0f} rows/s; "
      f"the whole batch by at(i) would take {n / (m / t_seq):.0f} s in this model")
b, = parse("gen 1\nbatch t/zero\nclaim c\ncall F(y)\na = list 0 -0.0\nx = distinct(a, 0)\ny = abs(x)\nspace a * x")
sequential = [b.args_of(env) for env in b.space.seq()]
assert len(b) == 3 and sequential == [b.args(i) for i in range(3)]
b, = parse("gen 1\nbatch t/u64\nclaim sampled\ncall F(a)\na = list 1\nspace sample 18446744073709551615 of (a) seed 0")
assert b.length() == M64 and b.args(M64 - 1) == ["3ff0000000000000"]
print(f"Refusals: {len(REFUSE)}; signed-zero product: 3 rows; u64 last index exercised")
print("FAILURES:", bad)
raise SystemExit(bool(bad))
