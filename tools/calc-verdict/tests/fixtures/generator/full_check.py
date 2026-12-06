"""full_check.py: slower checks of gen2.py (lane fsf2). (1) at(i) against plain loops on EVERY index of the ragged
batches; (2) decimal-typed values against an independent exact route (Fraction, decimal text); (3) the ROUND recipe's
derived x0 is the decimal-typed value its claim says. Usage: python3 full_check.py"""
import glob, time
from fractions import Fraction
from decimal import Decimal
from gen2 import *

B = {}
for f in sorted(glob.glob("recipes/*.gen")):
    for b in load(f): B[b.name] = b
bad = 0
for name in ["binom.dist.range/small-exhaustive-3", "binom.inv/exact-steps", "pmt/typed-loans", "binom.dist/p-edges",
             "binom.dist.range/small-exhaustive", "kinds/walks", "kinds/zip", "kinds/grids", "kinds/expressions", "text/number-formats"]:
    b = B[name]; t0 = time.time(); n = 0; ok = True
    for i, env in enumerate(b.space.seq()):
        ok &= b.args_of(env, 0, i) == b.args(i); n += 1
    ok &= n == len(b); bad += not ok
    print(f"{name:38s} every index ({n:,d}): at(i) == plain loops: {ok}   {time.time() - t0:.0f} s")

def axis_values(b, a): return [b.axes[a].nth(Env(b), t) for t in range(b.axes[a].length(Env(b)))]
def nearest(dec_text): return float(Fraction(Decimal(dec_text)))        # exact rational, then one correctly rounded conversion
checks = [("binom.dist/small-exhaustive", "p", [f"{k / 1000:.3f}" for k in range(1001)]),
          ("binom.dist/small-p-decimal", "p", [f"0.{k:06d}" for k in range(1, 489)]),
          ("pmt/typed-loans", "r0", [f"0.{k * 25:04d}" for k in range(1, 101)]),
          ("binom.inv/small-exhaustive", "alpha", [f"0.{k:03d}" for k in range(1, 1000)]),
          ("negbinom.dist/small-exhaustive", "p", [str(Decimal(k * 5) / 1000) for k in range(1, 201)]),
          ("kinds/grids", "d", ["-0.3", "-0.2", "-0.1", "0", "0.1", "0.2", "0.3"]),
          ("kinds/decades", "t", [f"{m}e{e}" for e in range(-300, 301) for m in (1, 2, 5)]),
          ("text/number-formats", "v", [str(Decimal(k) / 1000) for k in range(-2000, 2001)] + [f"{m}e{e}" for e in range(-12, 13) for m in ("1", "2.5", "9.995")])]
for name, a, texts in checks:
    got = axis_values(B[name], a); want = [nearest(t) for t in texts]
    ok = len(got) == len(want) and all(f2b(x) == f2b(y) for x, y in zip(got, want)); bad += not ok
    typed = all(f2b(float(t)) == f2b(y) for t, y in zip(texts, want))
    print(f"{name:38s} axis {a}: {len(got):,d} values equal the nearest double to each decimal: {ok}; float(text) agrees: {typed}")

b = B["round/decimal-halves"]; ok = True; minus = 0
for i in range(0, 2000000, 997):
    e = b.at(i); m, d = int(e["m"]), int(e["d"]); x0 = e["x0"]
    ok &= f2b(x0) == f2b(nearest(f"{m}5e-{d + 1}")); ok &= abs(to_compact(e["x"]) - to_compact(x0)) <= 2
bad += not ok
print(f"round/decimal-halves: x0 is the double nearest the decimal m5 * 10^-(d+1), x within 2 doubles, on {len(range(0, 2000000, 997)):,d} sampled indexes: {ok}")
print("FAILURES:", bad)
raise SystemExit(bool(bad))
