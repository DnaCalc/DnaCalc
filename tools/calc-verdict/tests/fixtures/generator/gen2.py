"""gen2.py: portable conformance reference of the recipe language dnacalc-gen/1 (lane fsf2, 2026-12-06).
Text parser, every axis kind of plan section 3.2, spaces (product with ragged factors, zip, sample, concatenation),
len() and at(i) without building lists for large axes, canonical text and ids, refusals. SPEC-NOTES.md beside this
file lists every place where the plan's text had to be made precise. Not product code: the Rust implementation of
milestone 1 is checked against golden.json and golden-mix.json written by golden.py."""
import re, struct, hashlib, math, bisect

M64 = (1 << 64) - 1
GOLD = 0x9E3779B97F4A7C15
MINN = 0x0010000000000000            # bits of the smallest normal double
MAXF = 0x7FEFFFFFFFFFFFFF


class GenError(Exception):
    pass


# ---- counter-based generator (plan 3.4) ----
def mix(key, i):
    z = (key + (i + 1) * GOLD) & M64
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
    return z ^ (z >> 31)


def key_of(batch, axis, seed, domain=""):       # UTF-8 of "dnacalc-gen/1" LF batch LF axis LF decimal seed; first 8 bytes, big-endian
    return int.from_bytes(hashlib.sha256(f"dnacalc-gen/1\n{batch}\n{axis}\n{seed}{domain}".encode()).digest()[:8], "big")


def size_u64(value):
    if not 0 <= value <= M64:
        raise GenError("space length exceeds u64")
    return value


def mulhi(x, n):                     # floor(x * n / 2^64): the range reduction, never rejection
    return (x * n) >> 64


# ---- doubles ----
def f2b(x): return struct.unpack(">Q", struct.pack(">d", x))[0]
def b2f(b): return struct.unpack(">d", struct.pack(">Q", b))[0]
CANONICAL_NAN = b2f(0x7FF8000000000000)

def isnum(v): return isinstance(v, float)


def is_value2_exact(x):              # rng.rs is_value2_exact: finite, not subnormal, not -0
    b = f2b(x); mag = b & 0x7FFFFFFFFFFFFFFF
    return mag <= MAXF and (mag == 0 and b == 0 or mag >= MINN)


def to_compact(v):                   # rng.rs f64_to_compact: 0 -> 0, smallest normal -> 1, ...
    mag = f2b(v) & 0x7FFFFFFFFFFFFFFF
    if mag < MINN: return 0
    c = mag - MINN + 1
    return c if v > 0 else -c


def from_compact(c):                 # rng.rs compact_to_f64
    if c == 0: return 0.0
    b = abs(c) - 1 + MINN
    if b > MAXF: raise GenError("an ulp step leaves the finite doubles")
    return b2f(b) if c > 0 else -b2f(b)


def step(x, delta):
    if not isnum(x) or not is_value2_exact(x):
        raise GenError("a bit step needs a Value2-exact centre")
    return from_compact(to_compact(x) + delta)


def cache_key(values):
    # Python float equality merges both signed zeros. Lengths may depend on distinct().
    return tuple(f2b(v) if isnum(v) else v for v in values)


def arithmetic(x):
    # Only arithmetic NaNs are canonical. Literal bits and operations that select an operand retain it.
    return CANONICAL_NAN if math.isnan(x) else x


def ffloor(x):
    if x != x or x in (math.inf, -math.inf): return x
    r = float(math.floor(x)); return math.copysign(r, x) if r == 0 else r
def ftrunc(x):
    if x != x or x in (math.inf, -math.inf): return x
    return math.copysign(float(math.trunc(x)), x)
def fdiv(a, b):
    if b == 0:
        if a == 0 or a != a: return CANONICAL_NAN
        return math.copysign(math.inf, a) * math.copysign(1.0, b)
    return arithmetic(a / b)
def fsqrt(x): return math.sqrt(x) if x >= 0 else (x if x == 0 else CANONICAL_NAN)
def fmin(a, b): return b if b < a else a      # defined by comparison: ties and NaN return the first argument
def fmax(a, b): return b if b > a else a
def pow2(i):
    i = toint(i, "pow2")
    if not -1022 <= i <= 1023: raise GenError("pow2 exponent outside -1022..1023")
    return b2f((i + 1023) << 52)
def pow10(i):
    i = toint(i, "pow10")
    if not 0 <= i <= 22: raise GenError("pow10(i) is defined for i 0..22")
    return float(10 ** i)
def powi(x, i):                      # rng.rs pow_u64: binary exponentiation, this multiplication order
    e = toint(i, "powi")
    if e < 0: raise GenError("powi exponent below 0")
    acc = 1.0
    while e > 0:
        if e & 1: acc *= x
        e >>= 1
        if e > 0: x *= x
    return arithmetic(acc)
def toint(v, what):
    if not isnum(v) or v != v or abs(v) > 2.0 ** 53 or v != math.floor(v): raise GenError(f"{what}: {v!r} is not an integer")
    return int(v)


FUNCS = {"floor": (1, ffloor), "trunc": (1, ftrunc), "abs": (1, abs), "sqrt": (1, fsqrt),
         "nextup": (1, lambda x: step(x, 1)), "nextdown": (1, lambda x: step(x, -1)),
         "min": (2, fmin), "max": (2, fmax), "clamp": (3, lambda x, lo, hi: fmin(fmax(x, lo), hi)),
         "pow2": (1, pow2), "pow10": (1, pow10), "powi": (2, powi)}
KINDS = {"ints", "list", "dec", "dyadic", "pow2", "pow10", "ulps", "around", "uniform", "loguniform", "randint", "mantissa",
         "strat", "distinct", "cat"}
RESERVED = KINDS | set(FUNCS) | {"gen", "batch", "claim", "call", "space", "sample", "of", "seed", "step", "in", "TRUE", "FALSE", "blank"}

TOK = re.compile(r'''\s*(?:(?P<str>"(?:[^"\\]|""|\\.)*")|(?P<hex>0x[0-9a-fA-F]{16})(?![0-9A-Za-z_])|(?P<num>\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)'''
                 r'''|(?P<err>\#[A-Z0-9/_]+[!?]?)|(?P<dd>\.\.)|(?P<name>[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)*)|(?P<pun>[()=,+\-*/^&]))''')


def decode_text(spelling):
    escapes = {"n": "\n", "r": "\r", "t": "\t", "\\": "\\"}
    def unescape(m):
        item = m.group()
        if item == '""':
            return '"'
        if item[1:] in escapes:
            return escapes[item[1:]]
        if len(item) == 6:
            return chr(int(item[2:], 16))
        raise GenError(f"invalid string escape {item!r}")
    return re.sub(r'""|\\u[0-9a-fA-F]{4}|\\.', unescape, spelling[1:-1])


def tokenize(line, where):
    out, pos, line = [], 0, line.rstrip()
    while pos < len(line):
        m = TOK.match(line, pos)
        if not m or m.end() == pos: raise GenError(f"{where}: cannot read {line[pos:]!r}")
        out.append((m.lastgroup, m.group(m.lastgroup))); pos = m.end()
    return out


class Env(dict):                     # bound axis values; derived axes are computed on first use
    def __init__(self, batch, bound=()):
        super().__init__(bound); self.b = batch
    def __missing__(self, name):
        ax = self.b.axes.get(name)
        if ax is None or ax.kind != "derived": raise GenError(f"batch {self.b.name}: axis {name} is not bound by the space")
        v = ax.fn(self); self[name] = v; return v


class Axis:                          # kind: enum (length, nth), rand (draw), derived (fn)
    def __init__(self, kind, deps=(), ldeps=(), length=None, nth=None, draw=None, fn=None):
        self.sampling = None
        self.kind, self.deps, self.ldeps = kind, set(deps), set(ldeps)
        self.length, self.nth, self.draw, self.fn = length, nth, draw, fn


class P:                             # recursive-descent parser over one line's tokens
    def __init__(self, toks, where): self.t, self.i, self.where = toks, 0, where
    def peek(self, k=0): return self.t[self.i + k] if self.i + k < len(self.t) else (None, None)
    def next(self):
        tok = self.peek(); self.i += 1
        if tok[0] is None: self.fail("line ends too early")
        return tok
    def end(self): return self.i >= len(self.t)
    def fail(self, msg): raise GenError(f"{self.where}: {msg}")
    def eat(self, text):
        if self.peek()[1] == text: self.i += 1; return True
        return False
    def expect(self, text):
        if not self.eat(text): self.fail(f"expected {text!r}, found {self.peek()[1]!r}")
    def name(self):
        k, t = self.next()
        if k != "name": self.fail(f"expected a name, found {t!r}")
        return t
    def sint(self):                  # signed integer literal
        neg = self.eat("-"); k, t = self.next()
        if k != "num" or not t.isdigit(): self.fail(f"expected an integer, found {t!r}")
        return -int(t) if neg else int(t)
    def sdec(self):                  # signed plain decimal literal, kept as text
        neg = self.eat("-"); k, t = self.next()
        if k != "num" or "e" in t.lower(): self.fail(f"expected a plain decimal, found {t!r}")
        return ("-" if neg else "") + t
    def number(self):                # decimal, 0x bits, 2^k or 10^k, with an optional sign: the double a user typing it gets
        neg = self.eat("-"); k, t = self.next()
        if k == "hex": v = b2f(int(t, 16))
        elif k == "num" and self.peek()[1] == "^":
            self.next(); e = self.sint()
            if t == "2": v = pow2(float(e))
            elif t == "10": v = float(f"1e{e}")
            else: self.fail("only 2^k and 10^k are literals")
        elif k == "num": v = float(t)
        else: self.fail(f"expected a number, found {t!r}")
        return -v if neg else v
    def literal(self):               # a typed cell value
        k, t = self.peek()
        if k == "str": self.next(); return ("s", decode_text(t))
        if k == "err": self.next(); return ("e", t)
        if k == "name" and t in ("TRUE", "FALSE"): self.next(); return ("b", t == "TRUE")
        if k == "name" and t == "blank": self.next(); return ("blank",)
        return self.number()
    # expressions over earlier axes: + - * /, unary minus, the functions of FUNCS, parentheses
    def expr(self):
        f, d = self.term()
        while self.peek()[1] in ("+", "-"):
            op = self.next()[1]; g, d2 = self.term(); d = d | d2
            f = (lambda f, g: lambda e: arithmetic(f(e) + g(e)))(f, g) if op == "+" else (lambda f, g: lambda e: arithmetic(f(e) - g(e)))(f, g)
        return f, d
    def term(self):
        f, d = self.unary()
        while self.peek()[1] in ("*", "/"):
            op = self.next()[1]; g, d2 = self.unary(); d = d | d2
            f = (lambda f, g: lambda e: arithmetic(f(e) * g(e)))(f, g) if op == "*" else (lambda f, g: lambda e: fdiv(f(e), g(e)))(f, g)
        return f, d
    def unary(self):
        if self.eat("-"):
            f, d = self.unary(); return (lambda e: -f(e)), d
        return self.atom()
    def atom(self):
        k, t = self.peek()
        if k == "pun" and t == "(":
            self.next(); f, d = self.expr(); self.expect(")"); return f, d
        if k == "name" and self.peek(1)[1] == "(":
            if t not in FUNCS: self.fail(f"unknown function {t}")
            self.next(); self.next(); args, d = [], set()
            while True:
                f, d2 = self.expr(); args.append(f); d |= d2
                if not self.eat(","): break
            self.expect(")"); n, fn = FUNCS[t]
            if len(args) != n: self.fail(f"{t} takes {n} argument(s)")
            return (lambda e: fn(*[a(e) for a in args])), d
        if k == "name":
            self.next(); where = self.where
            def var(e, t=t):
                v = e[t]
                if not isnum(v): raise GenError(f"{where}: {t} is not a number")
                return v
            return var, {t}
        v = self.number(); return (lambda e: v), set()
    def centre(self):                # literal, axis name or parenthesised expression (so that the range's sign is not read as a subtraction)
        k, t = self.peek()
        if k == "name": self.next(); return (lambda e: e[t]), {t}
        if k == "pun" and t == "(": return self.atom()
        v = self.number(); return (lambda e: v), set()
    def list_end(self, in_cat): return self.end() or (in_cat and self.peek()[1] in (",", ")"))
    def axis(self, in_cat=False):    # one axis definition after "name ="
        k, t = self.peek()
        if not (k == "name" and t in KINDS and not (t in FUNCS and self.peek(1)[1] == "(")):
            f, d = self.expr(); return Axis("derived", d, fn=f)
        self.next(); where = self.where
        if t == "ints":
            lo, d1 = self.expr(); self.expect(".."); hi, d2 = self.expr(); step = self.sint() if self.eat("step") else 1
            if step < 1: self.fail("step must be at least 1")
            def length(e): return max(0, (toint(hi(e), where) - toint(lo(e), where)) // step + 1)
            return Axis("enum", d1 | d2, d1 | d2, length, lambda e, i: float(toint(lo(e), where) + i * step))
        if t == "list":
            vals = []
            while not self.list_end(in_cat): vals.append(self.literal())
            if not vals: self.fail("empty list")
            return Axis("enum", length=lambda e: len(vals), nth=lambda e, i: vals[i])
        if t == "dec":               # the double nearest each decimal: (a + i*s) / 10^d, one correctly rounded division
            lo = self.sdec(); self.expect(".."); hi = self.sdec(); self.expect("step"); st = self.sdec()
            d = max(len(x.partition(".")[2]) for x in (lo, hi, st)); sc = 10 ** d
            def scaled(x): w, _, f = x.partition("."); return int(w + f.ljust(d, "0"))
            a, b, s = scaled(lo), scaled(hi), scaled(st)
            if s < 1 or d > 22 or max(abs(a), abs(b)) >= 2 ** 53: self.fail("dec: step must be positive, at most 22 decimals, scaled bounds below 2^53")
            n = max(0, (b - a) // s + 1)
            return Axis("enum", length=lambda e: n, nth=lambda e, i: (a + i * s) / sc)
        if t == "dyadic":            # j / 2^m for every multiple of 2^-m in [lo, hi]; m may name an earlier axis
            lo = self.sint(); self.expect(".."); hi = self.sint(); self.expect("/"); self.expect("2"); self.expect("^")
            if self.peek()[0] == "name": nm = self.name(); m = lambda e: toint(e[nm], where); d = {nm}
            else: mv = self.sint(); m = lambda e: mv; d = set()
            def chk(e):
                mm = m(e)
                if not 0 <= mm <= 52 or max(abs(lo), abs(hi)) << mm > 2 ** 53: raise GenError(f"{where}: dyadic exponent out of range")
                return mm
            return Axis("enum", d, d, lambda e: max(0, ((hi - lo) << chk(e)) + 1), lambda e, i: ((lo << m(e)) + i) / (1 << m(e)))
        if t == "pow2":
            lo = self.sint(); self.expect(".."); hi = self.sint()
            if not all(-1022 <= v <= 1023 for v in (lo, hi)): self.fail("pow2 exponent outside -1022..1023")
            return Axis("enum", length=lambda e: max(0, hi - lo + 1), nth=lambda e, i: pow2(float(lo + i)))
        if t == "pow10":             # decimal-typed m * 10^e: exponent slowest, multipliers in the order written
            lo = self.sint(); self.expect(".."); hi = self.sint(); mult = ["1"]
            if self.eat("x"):
                mult = []
                while not self.list_end(in_cat): mult.append(self.sdec())
                if not mult: self.fail("pow10: no multiplier after x")
            nm = len(mult)
            return Axis("enum", length=lambda e: max(0, hi - lo + 1) * nm, nth=lambda e, i: float(f"{mult[i % nm]}e{lo + i // nm}"))
        if t in ("ulps", "around"):  # consecutive Value2-exact doubles around a centre
            c, d = self.centre(); lo = self.sint(); self.expect(".."); hi = self.sint()
            def nth(e, i):
                v = c(e)
                if not isnum(v) or not is_value2_exact(v): raise GenError(f"{where}: the centre is not a Value2-exact number")
                return from_compact(to_compact(v) + lo + i)
            return Axis("enum", d, (), lambda e: max(0, hi - lo + 1), nth)
        if t == "uniform":           # lo + (hi - lo) * (top 53 bits * 2^-53), in binary64 in this order
            lo = self.number(); self.expect(".."); hi = self.number()
            return Axis("rand", draw=lambda u, v, i: arithmetic(lo + (hi - lo) * ((u >> 11) * 2.0 ** -53)))
        if t == "loguniform":        # binade from u, mantissa from a domain-separated stream: [2^A, 2^B)
            self.expect("2"); self.expect("^"); a = self.sint(); self.expect(".."); self.expect("2"); self.expect("^"); b = self.sint()
            if not -1022 <= a < b <= 1024: self.fail("loguniform needs -1022 <= A < B <= 1024")
            return Axis("rand", draw=lambda u, v, i: b2f(((a + mulhi(u, b - a) + 1023) << 52) | (v & ((1 << 52) - 1))))
        if t == "randint":
            lo = self.sint(); self.expect(".."); hi = self.sint()
            if hi < lo: self.fail("randint: empty range")
            return Axis("rand", draw=lambda u, v, i: float(lo + mulhi(u, hi - lo + 1)))
        if t == "mantissa":          # a double in [1, 2) with 52 random mantissa bits
            return Axis("rand", draw=lambda u, v, i: b2f(0x3FF0000000000000 | (u >> 12)))
        if t == "strat":             # stratum i mod K, jitter from the counter generator
            lo = self.number(); self.expect(".."); hi = self.number(); self.expect("in"); kk = self.sint()
            if kk < 1: self.fail("strat needs at least one stratum")
            return Axis("rand", draw=lambda u, v, i: arithmetic(lo + (hi - lo) * ((float(i % kk) + (u >> 11) * 2.0 ** -53) / float(kk))))
        if t == "distinct":          # the expressions in the order written, a value kept at its first occurrence only
            self.expect("("); fs, d = [], set()
            while True:
                f, d2 = self.expr(); fs.append(f); d |= d2
                if not self.eat(","): break
            self.expect(")")
            def vals(e):
                out, seen = [], set()
                for f in fs:
                    v = f(e); b = f2b(v)
                    if b not in seen: seen.add(b); out.append(v)
                return out
            return Axis("enum", d, d, lambda e: len(vals(e)), lambda e, i: vals(e)[i])
        if t == "cat":               # the values of each part in turn, under one name
            self.expect("("); parts = []
            while True:
                a = self.axis(in_cat=True)
                if a.kind != "enum": self.fail("cat joins enumerable axes only")
                parts.append(a)
                if not self.eat(","): break
            self.expect(")")
            def nth(e, i):
                for a in parts:
                    n = a.length(e)
                    if i < n: return a.nth(e, i)
                    i -= n
                raise IndexError(i)
            return Axis("enum", set().union(*[a.deps for a in parts]), set().union(*[a.ldeps for a in parts]),
                        lambda e: sum(a.length(e) for a in parts), nth)
        self.fail(f"unknown axis kind {t}")


class Product:                       # factors: tuples of names (one name, or several zipped with &); first factor slowest
    TABLE_LIMIT = 1 << 24
    def __init__(self, batch, factors):
        self.b, self.f = batch, factors
        self.bound = [n for g in factors for n in g]
        pos = {n: j for j, g in enumerate(factors) for n in g}
        def influences(n, seen):     # bound names that can change the value or length of axis n
            if n in seen: return
            seen.add(n); ax = batch.axes[n]
            for d in ax.deps | ax.ldeps: influences(d, seen)
        infl = []
        for g in factors:
            s = set()
            for n in g:
                for d in batch.axes[n].ldeps: influences(d, s)
            infl.append({n for n in s if n in pos})
        # need[j]: names bound before factor j that the lengths of factors j.. depend on
        self.need = [tuple(n for n in self.bound if pos[n] < j and any(n in infl[m] for m in range(j, len(factors))))
                     for j in range(len(factors) + 1)]
        self.tabled = [any(n in self.need[j + 1] for n in g) for j, g in enumerate(factors)]
        self._count, self._table, self.entries = {}, {}, 0
    def flen(self, j, env):
        ns = [self.b.axes[n].length(env) for n in self.f[j]]
        if len(set(ns)) != 1: raise GenError(f"batch {self.b.name}: zipped axes {' & '.join(self.f[j])} have lengths {ns}")
        return ns[0]
    def count(self, j, key):         # invocations headed by one combination of the needed earlier values
        if j == len(self.f): return 1
        c = self._count.get((j, cache_key(key)))
        if c is None:
            if self.tabled[j]: c = self.table(j, key)[-1]
            else:
                env = Env(self.b, zip(self.need[j], key))
                c = self.flen(j, env) * self.count(j + 1, tuple(env[x] for x in self.need[j + 1]))
            self._count[(j, cache_key(key))] = size_u64(c)
        return c
    def table(self, j, key):         # prefix sums over the values of factor j
        t = self._table.get((j, cache_key(key)))
        if t is None:
            env0 = Env(self.b, zip(self.need[j], key)); n = self.flen(j, env0); t = [0]
            self.entries += n
            if self.entries > self.TABLE_LIMIT: raise GenError(f"batch {self.b.name}: prefix tables exceed 2^24 entries")
            for i in range(n):
                env = Env(self.b, zip(self.need[j], key))
                for nm in self.f[j]: env[nm] = self.b.axes[nm].nth(env0, i)
                t.append(t[-1] + self.count(j + 1, tuple(env[x] for x in self.need[j + 1])))
            self._table[(j, cache_key(key))] = t
        return t
    def __len__(self): return self.count(0, ())
    def at(self, i):
        env = Env(self.b)
        for j, g in enumerate(self.f):
            key = tuple(env[x] for x in self.need[j])
            if self.tabled[j]:
                t = self.table(j, key); k = bisect.bisect_right(t, i) - 1; i -= t[k]
            else:
                c = self.count(j + 1, tuple(env[x] for x in self.need[j + 1])); k, i = divmod(i, c)
                self.flen(j, env)
            vals = [self.b.axes[nm].nth(env, k) for nm in g]
            for nm, v in zip(g, vals): env[nm] = v
        return env
    def seq(self, j=0, bound=None):  # plain nested loops, written apart from at(): the cross-check
        bound = {} if bound is None else bound
        if j == len(self.f): yield Env(self.b, bound); return
        for k in range(self.flen(j, Env(self.b, bound))):
            env = Env(self.b, {n: v for n, v in bound.items() if n not in self.f[j]})
            vals = [self.b.axes[nm].nth(env, k) for nm in self.f[j]]
            for nm, v in zip(self.f[j], vals): bound[nm] = v
            yield from self.seq(j + 1, bound)
        for nm in self.f[j]: bound.pop(nm, None)


class Sample:                        # N invocations; every listed axis draws its own position or value from (batch, axis, seed, index)
    def __init__(self, batch, n, names, seed):
        self.b, self.n, self.bound, self.seed = batch, n, names, seed
        self.keys = [key_of(batch.name, a, seed) for a in names]
        self.mantissa_keys = [key_of(batch.name, a, seed, "\nmantissa") if batch.axes[a].sampling == "loguniform" else None for a in names]
    def __len__(self): return self.n
    def at(self, i):
        env = Env(self.b)
        for a, key, mk in zip(self.bound, self.keys, self.mantissa_keys):
            ax = self.b.axes[a]; u = mix(key, i)
            if ax.kind == "rand": env[a] = ax.draw(u, mix(mk, i) if mk is not None else None, i)
            else:
                n = ax.length(env)
                if n == 0: raise GenError(f"batch {self.b.name}: index {i}: axis {a} is empty")
                env[a] = ax.nth(env, mulhi(u, n))
        return env
    def seq(self):
        for i in range(self.n): yield self.at(i)


class Concat:                        # S1 + S2: the index ranges follow each other
    def __init__(self, parts):
        self.parts = parts; self.starts = [0]
        for p in parts: self.starts.append(size_u64(self.starts[-1] + p.__len__()))
    def __len__(self): return self.starts[-1]
    def at(self, i):
        k = bisect.bisect_right(self.starts, i) - 1; return self.parts[k].at(i - self.starts[k])
    def seq(self):
        for p in self.parts: yield from p.seq()


def token(v):                        # the golden-vector form of one argument
    if isnum(v): return f"{f2b(v):016x}"
    if v[0] == "b": return "TRUE" if v[1] else "FALSE"
    if v[0] == "s": return "t:" + v[1].encode("utf-16-be", errors="surrogatepass").hex()
    if v[0] == "e": return v[1]
    return "blank"


class Batch:
    def __init__(self, name, where):
        self.name, self.where, self.claim, self.calls, self.axes, self.order = name, where, None, [], {}, []
        self.space, self.canon_axes, self.canon_space, self.canon_calls, self.terms = None, [], None, [], []
    def finish(self):
        w = f"batch {self.name}"
        if self.claim is None: raise GenError(f"{w}: no claim line")
        if not self.calls: raise GenError(f"{w}: no call line")
        if self.space is None: raise GenError(f"{w}: no space line")
        self.length()
        if any(isinstance(t, Sample) for t in self.terms) and re.search(r"\bexhaustive\b", self.claim, re.I):
            raise GenError(f"{w}: an exhaustive claim cannot include a sample")
        def reach(n, seen):
            if n in seen: return
            if n not in self.axes: raise GenError(f"{w}: {n} is not an axis")
            seen.add(n)
            for d in self.axes[n].deps | self.axes[n].ldeps: reach(d, seen)
        used_any = set()
        for fname, args in self.calls:
            used = set()
            for a in args:
                if a[0] == "axis": reach(a[1], used)
            used_any |= used
            for t in self.terms:
                for n in t.bound:
                    if n not in used: raise GenError(f"{w}: {fname} does not use axis {n}; the batch would repeat invocations")
                for n in used:
                    if self.axes[n].kind != "derived" and n not in t.bound: raise GenError(f"{w}: {fname} needs axis {n}, which the space does not bind")
        for n in self.axes:
            if n not in used_any: raise GenError(f"{w}: axis {n} is defined and never used")
        body = "gen 1\n" + f"batch {self.name}\n" + "".join(l + "\n" for l in self.canon_axes) + self.canon_space + "\n"
        self.canonical = body
        self.batch_id = hashlib.sha256(body.encode()).hexdigest()         # what is enumerated: axes and space
        self.run_ids = [hashlib.sha256((body + c + "\n").encode()).hexdigest() for c in self.canon_calls]   # one per call line
        self.text_id = hashlib.sha256((body + f"claim {self.claim}\n" + "".join(c + "\n" for c in self.canon_calls)).encode()).hexdigest()
    def length(self): return self.space.__len__()  # len() itself is limited to Py_ssize_t
    def __len__(self): return self.length()
    def at(self, i):
        if not 0 <= i < self.length(): raise IndexError(i)
        return self.space.at(i)
    def args_of(self, env, call=0, index=None):
        out = []
        for pos, a in enumerate(self.calls[call][1]):
            v = env[a[1]] if a[0] == "axis" else a[1]
            if isnum(v) and not is_value2_exact(v):
                raise GenError(f"batch {self.name}: index {index}: argument {pos + 1} of {self.calls[call][0]} is {v!r} "
                               f"(bits {f2b(v):016x}), which Value2 cannot carry")
            out.append(token(v))
        return out
    def args(self, i, call=0): return self.args_of(self.at(i), call, i)


def parse(text, file="<text>"):
    batches, cur, seen_gen = [], None, False
    for ln, raw in enumerate(text.split("\n"), 1):
        where = f"{file}:{ln}"; s = raw.strip()
        if not s or s.startswith("#"): continue            # a comment is a whole line starting with #
        head = s.split(None, 1); kw = head[0]; rest = head[1].strip() if len(head) > 1 else ""
        if kw == "gen":
            if rest != "1" or seen_gen or cur is not None: raise GenError(f"{where}: expected one 'gen 1' line first")
            seen_gen = True; continue
        if not seen_gen: raise GenError(f"{where}: the file must start with 'gen 1'")
        if kw == "batch":
            if not re.fullmatch(r"[a-z0-9][a-z0-9._/-]*", rest): raise GenError(f"{where}: batch name {rest!r}")
            if cur is not None: cur.finish()
            if any(b.name == rest for b in batches): raise GenError(f"{where}: batch {rest} appears twice")
            cur = Batch(rest, where); batches.append(cur); continue
        if cur is None: raise GenError(f"{where}: expected 'batch <name>'")
        if kw == "claim":
            if cur.claim is not None or not rest: raise GenError(f"{where}: one non-empty claim per batch")
            cur.claim = " ".join(rest.split()); continue
        toks = tokenize(s, where); p = P(toks, where); canon = " ".join(t for _, t in toks)
        if kw == "call":
            p.next(); fname = p.name(); p.expect("("); args = []
            while True:
                k, t = p.peek()
                if k == "name" and t not in ("TRUE", "FALSE", "blank"): p.next(); args.append(("axis", t))
                else: args.append(("lit", p.literal()))
                if not p.eat(","): break
            p.expect(")")
            if not p.end(): p.fail("text after the call")
            if any(f == fname for f, _ in cur.calls): p.fail(f"{fname} is called twice in one batch")
            cur.calls.append((fname, args)); cur.canon_calls.append(canon); continue
        if kw == "space":
            if cur.space is not None: p.fail("one space per batch")
            p.next(); terms = []
            while True:
                if p.eat("sample"):
                    n = p.sint(); p.expect("of"); p.expect("("); names = [p.name()]
                    while p.eat(","): names.append(p.name())
                    p.expect(")"); p.expect("seed"); seed = p.sint()
                    for a in names:
                        if a not in cur.axes: p.fail(f"{a} is not an axis")
                    if len(set(names)) != len(names) or n < 1: p.fail("sample: repeated axis or empty sample")
                    if any(cur.axes[a].kind == "derived" for a in names): p.fail("a sample binds independent axes")
                    if sum(cur.axes[a].sampling == "strat" for a in names) > 1: p.fail("at most one strat axis per sample")
                    for j, a in enumerate(names):          # an axis may read only axes listed before it (through derived ones)
                        def chk(nm, seen):
                            if nm in seen: return
                            seen.add(nm)
                            if cur.axes[nm].kind != "derived" and nm not in names[:j]: p.fail(f"{a} depends on {nm}, which must be listed before it in the sample")
                            if cur.axes[nm].kind == "derived":
                                for d in cur.axes[nm].deps: chk(d, seen)
                        for d in cur.axes[a].deps | cur.axes[a].ldeps: chk(d, set())
                    terms.append(Sample(cur, size_u64(n), names, seed))
                else:
                    factors = []
                    while True:
                        g = [p.name()]
                        while p.eat("&"): g.append(p.name())
                        for a in g:
                            if a not in cur.axes: p.fail(f"{a} is not an axis")
                            if cur.axes[a].kind != "enum": p.fail(f"{a} has no length; a product or zip takes enumerable axes (random axes go in a sample)")
                        factors.append(tuple(g))
                        if not p.eat("*"): break
                    flat = [a for g in factors for a in g]
                    if len(set(flat)) != len(flat): p.fail("an axis appears twice in a product")
                    for j, g in enumerate(factors):
                        early = {a for h in factors[:j] for a in h}
                        def chk(n, seen):
                            if n in seen: return
                            seen.add(n)
                            if cur.axes[n].kind != "derived" and n not in early: p.fail(f"{'&'.join(g)} depends on {n}, which must be an earlier factor")
                            if cur.axes[n].kind == "derived":
                                for d in cur.axes[n].deps: chk(d, seen)
                        for a in g:
                            for d in cur.axes[a].deps | cur.axes[a].ldeps: chk(d, set())
                    terms.append(Product(cur, factors))
                if not p.eat("+"): break
            if not p.end(): p.fail(f"unexpected {p.peek()[1]!r} in the space")
            cur.terms = terms; cur.space = terms[0] if len(terms) == 1 else Concat(terms); cur.canon_space = canon; continue
        name = p.name()                                    # an axis line
        if name in RESERVED or "." in name: p.fail(f"{name} cannot name an axis")
        if name in cur.axes: p.fail(f"axis {name} is defined twice")
        if cur.space is not None: p.fail("axes come before the space line")
        p.expect("="); spelling = p.peek()[1]; ax = p.axis()
        if ax.kind == "rand": ax.sampling = spelling
        if not p.end(): p.fail(f"unexpected {p.peek()[1]!r}")
        for d in ax.deps | ax.ldeps:
            if d not in cur.axes: p.fail(f"{name} reads {d}, which is not an earlier axis")
        cur.axes[name] = ax; cur.order.append(name); cur.canon_axes.append(canon)
    if cur is not None: cur.finish()
    if not batches: raise GenError(f"{file}: no batch")
    return batches


def load(path):
    with open(path, encoding="utf-8") as f: return parse(f.read(), path.rsplit("/", 1)[-1])


if __name__ == "__main__":           # gen2.py <recipe file> [batch] [a..b]: print lengths, or the invocations a..b of one batch
    import sys
    bs = load(sys.argv[1])
    if len(sys.argv) < 4:
        for b in bs: print(f"{b.name:40s} {b.length():>12,d}  batch {b.batch_id}  " + "  ".join(f"{f} {r}" for (f, _), r in zip(b.calls, b.run_ids)))
    else:
        b = next(x for x in bs if x.name == sys.argv[2]); lo, _, hi = sys.argv[3].partition("..")
        for i in range(int(lo), int(hi or lo) + 1):
            for c, (f, _) in enumerate(b.calls): print(i, f, " ".join(b.args(i, c)))
