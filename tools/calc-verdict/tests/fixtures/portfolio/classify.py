"""Reference classifier of the per-function test portfolio, version 1 (dc-vluns, PF.1).

Specification: docs/reference/function-test-kit.md. Design: docs/design/function-test-portfolio.md,
sections 3.1 and 4.1. Standard library only, so any implementer can run it.

    python3 classify.py [--axes <F>.axes.json] [--json] <label>=<file> [<label>=<file> ...]

A file is a witness set (`dnacalc-witness-set/1`, one JSON object, or `/2`, one JSON object per
line) or a judge trace (`cargo xtask witness judge --trace`, one row per line). Every set is
measured on its own: rows, signatures, the typed range held of declared (kinds and error kinds per
argument position, pairs of kinds across two positions), the universal numeric strata of the
arguments held of declared, and, with an axes file, the regime cells held of declared.
"""
import itertools
import json
import math
import re
import struct
import sys

CLASSIFIER = "dnacalc-portfolio-classifier/1"

ERRORS = ("null", "div0", "value", "ref", "name", "num", "na", "busy", "getting_data", "spill",
          "calc", "field", "blocked", "connect")
KINDS = ("number", "logical", "text-empty", "text-numeric", "text-other", "blank", "missing",
         "error", "array-1x1", "array-row", "array-column", "array-2d")
SIGNS = ("neg", "pos")
BANDS = ("subnormal", "below-1", "one", "int-below-2^31", "non-integer", "int-2^31-2^53",
         "2^53-2^1000", "from-2^1000")
STRATA = ("+0", "-0") + tuple("%s/%s" % (s, b) for s in SIGNS for b in BANDS)
NUMERIC_TEXT = re.compile(r" *[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)? *")


# ---- values -------------------------------------------------------------------------------------

def error_name(name):
    """The wire name of an error: version 2 writes it, version 1 wrote the Rust variant name."""
    low = re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower() if name != "NA" else "na"
    if low not in ERRORS:
        raise ValueError("unknown error %r" % name)
    return low


def number(bits):
    return ("number", struct.unpack("<d", struct.pack("<Q", bits))[0], bits)


def units_text(hexdigits):
    if len(hexdigits) % 4:
        raise ValueError("text is not 4 hex digits per UTF-16 code unit")
    units = [int(hexdigits[i:i + 4], 16) for i in range(0, len(hexdigits), 4)]
    return "".join(chr(u) for u in units)  # lone surrogates stay as code points


def typed(node):
    """A value in the typed form (version 2 and calc-verdict's typed.rs)."""
    (kind, inner), = node.items()
    if kind == "number":
        return number(int(inner, 16))
    if kind == "text":
        return ("text", units_text(inner))
    if kind == "logical":
        return ("logical", bool(inner))
    if kind == "error":
        return ("error", error_name(inner))
    if kind == "empty":
        return ("blank",)
    if kind == "missing":
        return ("missing",)
    if kind == "array":
        cells = [typed(c) for c in inner["cells"]]
        return ("array", inner["rows"], inner["columns"], cells)
    raise ValueError("unknown value kind %r" % kind)


def v1_formed(node):
    """A version 1 argument token with its form: {"literal": token} was written in the formula,
    {"range": token} is a worksheet range, a plain list is an array expression (literal), any other
    token a value in a cell."""
    if isinstance(node, dict) and len(node) == 1 and "literal" in node:
        return v1_argument(node["literal"]), "literal"
    if isinstance(node, dict) and len(node) == 1 and "range" in node:
        return v1_argument(node["range"]), "cell"
    value = v1_argument(node)
    return value, "literal" if value[0] == "array" else "cell"


def v1_row(tokens):
    """The arguments and forms of a version 1 row (forms None when every argument is in a cell)."""
    pairs = [v1_formed(t) for t in tokens]
    forms = [f for _, f in pairs]
    return [v for v, _ in pairs], forms if any(f != "cell" for f in forms) else None


def v1_argument(node):
    """An argument in version 1: "0x" and 16 hex digits is a number, any other string text."""
    if isinstance(node, dict) and len(node) == 1 and ("literal" in node or "range" in node):
        return v1_formed(node)[0]
    if isinstance(node, bool):
        return ("logical", node)
    if node is None:
        return ("blank",)
    if isinstance(node, dict) and "error" in node:
        return ("error", error_name(node["error"]))
    if isinstance(node, dict):
        return typed(node)
    if isinstance(node, list):
        rows = node if node and all(isinstance(r, list) for r in node) else [node]
        cells = [v1_argument(c) for r in rows for c in r]
        return ("array", len(rows), len(rows[0]) if rows else 0, cells)
    if isinstance(node, str):
        if node.startswith("0x") and len(node) == 18:
            return number(int(node[2:], 16))
        return ("text", node)
    raise ValueError("not a version 1 argument: %r" % (node,))


def v1_result(text):
    if text == "empty":
        return ("blank",)
    if text.startswith("0x") and len(text) == 18:
        return number(int(text[2:], 16))
    if text.startswith("error:"):
        return ("error", error_name(text[6:]))
    if text.startswith("logical:"):
        return ("logical", text[8:].lower() == "true")
    if text.startswith("text:"):
        return ("text", text[5:])
    if text.startswith("array:"):
        return typed(json.loads(text[6:]))
    raise ValueError("not a version 1 result: %r" % text)


def load(path):
    """Rows as (arguments, forms, result) in the file's order."""
    with open(path, encoding="utf-8") as f:
        text = f.read()
    rows = []
    first = text.lstrip()[:200]
    if '"dnacalc-witness-set/2"' in first.split("\n", 1)[0]:
        for line in text.splitlines()[1:]:
            if line.strip():
                r = json.loads(line)
                rows.append(([typed(a) for a in r["args"]], r.get("forms"), typed(r["expected"])))
        return rows
    if '"dnacalc-witness-set/1"' in first:
        for w in json.loads(text)["witnesses"]:
            args, forms = v1_row(w["args"])
            rows.append((args, forms, v1_result(w.get("expected_bits", w.get("expected")))))
        return rows
    for line in text.splitlines():  # a judge trace
        if line.strip():
            r = json.loads(line)
            args, forms = v1_row(r["args"])
            rows.append((args, forms, v1_result(r["expected"])))
    return rows


# ---- kinds and strata ---------------------------------------------------------------------------

def kind(value, form=None):
    k = value[0]
    if k == "text":
        k = "text-empty" if value[1] == "" else "text-numeric" if NUMERIC_TEXT.fullmatch(value[1]) else "text-other"
    elif k == "array":
        rows, cols = value[1], value[2]
        k = ("array-1x1" if rows * cols == 1 else "array-row" if rows == 1 else
             "array-column" if cols == 1 else "array-2d")
    # A formula has no literal for an empty cell, and an omitted argument has no form.
    return k if form in (None, "cell") or k in ("blank", "missing") else k + "@" + form


def literal_kinds():
    """The kinds a literal written in the formula can have: every kind but blank and missing."""
    return [k for k in KINDS if k not in ("blank", "missing")]


def stratum(x, bits):
    """One of the 18 strata, or nan, neg/infinite, pos/infinite, which are none of them: Excel's
    arguments are finite, but a reading can carry them (ROUND's w111roundendpoint-ROUND-03013)."""
    if x != x:
        return "nan"
    if x == 0:
        return "-0" if bits >> 63 else "+0"
    if math.isinf(x):
        return "neg/infinite" if x < 0 else "pos/infinite"
    a = abs(x)
    if a < 2.0 ** -1022:
        band = "subnormal"
    elif a < 1:
        band = "below-1"
    elif a == 1:
        band = "one"
    elif a != math.floor(a):
        band = "non-integer"
    elif a < 2.0 ** 31:
        band = "int-below-2^31"
    elif a < 2.0 ** 53:
        band = "int-2^31-2^53"
    elif a < 2.0 ** 1000:
        band = "2^53-2^1000"
    else:
        band = "from-2^1000"
    return ("neg/" if x < 0 else "pos/") + band


def result_class(value):
    if value[0] == "number":
        return stratum(value[1], value[2])
    if value[0] == "error":
        return "error:" + value[1]
    return kind(value)


# ---- axes ---------------------------------------------------------------------------------------

TOKEN = re.compile(r"[ \t\r\n]*(?:(?P<num>[0-9]+(?:\.[0-9]*)?(?:[eE][+-]?[0-9]+)?|\.[0-9]+(?:[eE][+-]?[0-9]+)?)"
                   r"|(?P<name>[A-Za-z_][A-Za-z0-9_]*)|(?P<op><=|>=|==|!=|[-+*/(),<>]))")
COMPARE = ("<", "<=", ">", ">=", "==", "!=")
CALLS = ("floor", "abs", "sqrt", "min", "max", "pow2")


class AxesError(ValueError):
    pass


def tokens(text):
    out, pos = [], 0
    while pos < len(text):
        if text[pos:].strip(" \t\r\n") == "":
            break
        m = TOKEN.match(text, pos)
        if not m:
            raise AxesError("cannot read %r at %d" % (text, pos))
        out.append(("num", m.group("num")) if m.group("num") else
                   ("name", m.group("name")) if m.group("name") else ("op", m.group("op")))
        pos = m.end()
    return out


def parse(text):
    """An expression of the axes language (function-test-kit.md, section 5) as a nested tuple."""
    toks, i = tokens(text), [0]

    def peek():
        return toks[i[0]] if i[0] < len(toks) else (None, None)

    def take(kind=None, value=None):
        t = peek()
        if t[0] is None or (kind and t[0] != kind) or (value and t[1] != value):
            raise AxesError("%r: expected %s at token %d" % (text, value or kind, i[0]))
        i[0] += 1
        return t

    def word(w):
        return peek() == ("name", w)

    def or_():
        node = and_()
        while word("or"):
            take()
            node = ("or", node, and_())
        return node

    def and_():
        node = not_()
        while word("and"):
            take()
            node = ("and", node, not_())
        return node

    def not_():
        if word("not"):
            take()
            return ("not", not_())
        return compare()

    def compare():
        node = sum_()
        if peek()[0] == "op" and peek()[1] in COMPARE:
            op = take()[1]
            node = (op, node, sum_())
            if peek()[0] == "op" and peek()[1] in COMPARE:
                raise AxesError("%r: one comparison at a time" % text)
        return node

    def sum_():
        node = product()
        while peek()[0] == "op" and peek()[1] in "+-":
            op = take()[1]
            node = (op, node, product())
        return node

    def product():
        node = unary()
        while peek()[0] == "op" and peek()[1] in "*/":
            op = take()[1]
            node = (op, node, unary())
        return node

    def unary():
        if peek() == ("op", "-"):
            take()
            return ("neg", unary())
        return atom()

    def atom():
        t = peek()
        if t[0] == "num":
            take()
            return ("num", float(t[1]))
        if t == ("op", "("):
            take()
            node = or_()
            take("op", ")")
            return node
        if t[0] == "name" and t[1] not in ("and", "or", "not"):
            take()
            if t[1] in CALLS and peek() == ("op", "("):
                take()
                args = [or_()]
                while peek() == ("op", ","):
                    take()
                    args.append(or_())
                take("op", ")")
                return ("call", t[1], args)
            return ("true",) if t[1] == "true" else ("name", t[1])
        raise AxesError("%r: unexpected token %d" % (text, i[0]))

    node = or_()
    if i[0] != len(toks):
        raise AxesError("%r: unexpected token %d" % (text, i[0]))
    return node


def number_of(v, text):
    if isinstance(v, bool):
        raise AxesError("a truth value where a number is needed")
    return v


def evaluate(node, env):
    """binary64 arithmetic, rounded to nearest; truth values and numbers never mix."""
    op = node[0]
    if op == "num":
        return node[1]
    if op == "true":
        return True
    if op == "name":
        if node[1] not in env:
            raise AxesError("unknown name %r" % node[1])
        return env[node[1]]
    if op in ("and", "or"):
        a = evaluate(node[1], env)
        if not isinstance(a, bool):
            raise AxesError("%s takes truth values" % op)
        if a == (op == "or"):
            return a
        b = evaluate(node[2], env)
        if not isinstance(b, bool):
            raise AxesError("%s takes truth values" % op)
        return b
    if op == "not":
        a = evaluate(node[1], env)
        if not isinstance(a, bool):
            raise AxesError("not takes a truth value")
        return not a
    if op == "neg":
        return -number_of(evaluate(node[1], env), op)
    if op == "call":
        args = [number_of(evaluate(a, env), op) for a in node[2]]
        name = node[1]
        if name in ("floor", "abs", "sqrt", "pow2") and len(args) != 1:
            raise AxesError("%s takes one argument" % name)
        if name in ("min", "max") and len(args) < 2:
            raise AxesError("%s takes two or more arguments" % name)
        x = args[0]
        if name == "floor":
            return float(math.floor(x))
        if name == "abs":
            return abs(x)
        if name == "sqrt":
            if x < 0:
                raise AxesError("sqrt of a negative number")
            return math.sqrt(x)
        if name == "pow2":
            if x != math.floor(x) or not -1074 <= x <= 1023:
                raise AxesError("pow2 takes an integer from -1074 to 1023")
            return math.ldexp(1.0, int(x))
        best = x
        for y in args[1:]:
            if (y < best) if name == "min" else (y > best):
                best = y
        return best
    a, b = number_of(evaluate(node[1], env), op), number_of(evaluate(node[2], env), op)
    if op == "+":
        return a + b
    if op == "-":
        return a - b
    if op == "*":
        return a * b
    if op == "/":
        if b == 0:
            raise AxesError("division by zero")
        return a / b
    return {"<": a < b, "<=": a <= b, ">": a > b, ">=": a >= b, "==": a == b, "!=": a != b}[op]


class Axes:
    def __init__(self, path):
        with open(path, encoding="utf-8") as f:
            d = json.load(f)
        if d.get("format") != "dnacalc-axes/1":
            raise ValueError("%s: format is not dnacalc-axes/1" % path)
        self.function = d["function"]
        self.arity = d["arity"]
        self.inputs = d["inputs"]
        self.forms = d.get("forms", ["cell"])
        self.variadic = d.get("variadic", False)
        if not isinstance(self.variadic, bool) or (self.variadic and self.arity < 2):
            raise AxesError("variadic: true or false, and a variadic file declares two positions or more")
        self.let = [(name, parse(expr)) for name, expr in d.get("let", [])]
        self.axes = [(a["name"], [(s, parse(c)) for s, c in a["strata"]]) for a in d["axes"]]
        self.unreachable = d.get("unreachable", [])
        labels = {name: {s for s, _ in strata} for name, strata in self.axes}
        for entry in self.unreachable:
            for k, v in entry["where"].items():
                if k not in labels or v not in labels[k]:
                    raise AxesError("unreachable entry names no stratum: %s = %s" % (k, v))

    def declared_cells(self):
        names = [n for n, _ in self.axes]
        cells = set(itertools.product(*[[s for s, _ in strata] for _, strata in self.axes]))
        for entry in self.unreachable:
            where = entry["where"]
            cells = {c for c in cells if not all(c[names.index(k)] == v for k, v in where.items())}
        return cells

    def literal(self):
        return "literal" in self.forms

    def positions(self, count):
        """The argument indexes at the declared positions: all of them, or in a variadic file the
        first arity - 1 and, from arity arguments on, the last."""
        if self.variadic and count > self.arity:
            return list(range(self.arity - 1)) + [count - 1]
        return list(range(count))

    def project(self, args, forms):
        keep = self.positions(len(args))
        forms = forms if self.literal() else None
        return [args[i] for i in keep], [forms[i] for i in keep] if forms else None

    def cell(self, args):
        """The regime cell of a row, or None when an argument is not of the kind computed on. In a
        variadic file the names are count, total and product (left to right in binary64), least,
        greatest, largest and smallest (the greatest and least magnitude), and a1 on for the
        positions the row has."""
        if not (len(args) == self.arity or (self.variadic and args)):
            return None
        numbers = []
        for i, value in enumerate(args):
            want = self.inputs[min(i, self.arity - 1)]
            if value[0] == "number":
                numbers.append(value[1])
            elif want == "flag" and value[0] == "logical":
                numbers.append(1.0 if value[1] else 0.0)
            else:
                return None
        env = {}
        if self.variadic:
            for p, i in enumerate(self.positions(len(numbers))):
                env["a%d" % (p + 1)] = numbers[i]
            total = 0.0
            for x in numbers:
                total += x
            product = 1.0
            for x in numbers:
                product *= x
            least = greatest = numbers[0]
            largest, smallest = 0.0, abs(numbers[0])
            for x in numbers:
                least = x if x < least else least
                greatest = x if x > greatest else greatest
                largest = abs(x) if abs(x) > largest else largest
                smallest = abs(x) if abs(x) < smallest else smallest
            env.update({"count": float(len(numbers)), "total": total, "product": product, "least": least,
                        "greatest": greatest, "largest": largest, "smallest": smallest})
        else:
            for i, x in enumerate(numbers):
                env["a%d" % (i + 1)] = x
        for name, expr in self.let:
            env[name] = number_of(evaluate(expr, env), name)
        out = []
        for name, strata in self.axes:
            for label, cond in strata:
                held = evaluate(cond, env)
                if not isinstance(held, bool):
                    raise AxesError("axis %s, stratum %s: the condition is not a truth value" % (name, label))
                if held:
                    out.append(label)
                    break
            else:
                raise ValueError("axis %s: no stratum holds" % name)
        return tuple(out)


# ---- measures -----------------------------------------------------------------------------------

def measure(rows, axes=None):
    """The range of a row set: typed (kinds and error kinds per position, kind pairs across two
    positions), universal numeric strata per argument, and declared regime cells."""
    signatures, typed_held, strata, results, cells = set(), set(), set(), set(), set()
    arities = set()
    literal = axes is not None and axes.literal()
    for full_args, full_forms, result in rows:
        full_forms = full_forms if literal else None
        arities.add(len(full_args))
        signatures.add((len(full_args),) + tuple(
            kind(v, full_forms[i] if full_forms else None) for i, v in enumerate(full_args)))
        args, forms = axes.project(full_args, full_forms) if axes else (full_args, None)
        ks = [kind(v, forms[i] if forms else None) for i, v in enumerate(args)]
        for i, k in enumerate(ks):
            typed_held.add(("kind", i, k))
        for (i, a), (j, b) in itertools.combinations(enumerate(ks), 2):
            typed_held.add(("pair", i, a, j, b))
        for i, v in enumerate(args):
            if v[0] == "error":
                typed_held.add(("error", i, v[1]))
            if v[0] == "number" and stratum(v[1], v[2]) in STRATA:
                strata.add((i, stratum(v[1], v[2])))
        results.add(result_class(result))
        if axes is not None:
            c = axes.cell(full_args)
            if c is not None:
                cells.add(c)
    arity = axes.arity if axes else max(arities, default=0)
    kinds = len(KINDS) + (len(literal_kinds()) if literal else 0)
    typed_declared = arity * kinds + arity * len(ERRORS) + math.comb(arity, 2) * kinds * kinds
    out = {
        "rows": len(rows),
        "signatures": len(signatures),
        "typed": len(typed_held),
        "typed_declared": typed_declared,
        "strata": len(strata),
        "strata_declared": arity * len(STRATA),
        "results": sorted(results),
        "cover": greedy_cover(rows, axes),
    }
    if axes is not None:
        declared = axes.declared_cells()
        out["cells"] = len(cells & declared)
        out["cells_declared"] = len(declared)
        out["cells_outside_declared"] = len(cells - declared)
    return out


def greedy_cover(rows, axes=None):
    """Rows a greedy cover needs to hold the same kind pairs (rows of one signature hold the same)."""
    todo, groups = set(), set()
    for args, forms, _ in rows:
        args, forms = axes.project(args, forms) if axes else (args, None)
        ks = [kind(v, forms[i] if forms else None) for i, v in enumerate(args)]
        p = frozenset((i, a, j, b) for (i, a), (j, b) in itertools.combinations(enumerate(ks), 2))
        groups.add(p)
        todo |= p
    chosen = 0
    while todo:
        best = max(groups, key=lambda g: len(g & todo))
        if not best & todo:
            break
        todo -= best
        chosen += 1
    return chosen


def main(argv):
    axes = None
    if "--axes" in argv:
        i = argv.index("--axes")
        axes = Axes(argv[i + 1])
        argv = argv[:i] + argv[i + 2:]
    as_json = "--json" in argv
    sets = [a.split("=", 1) for a in argv if "=" in a]
    report = {"classifier": CLASSIFIER, "axes": axes.function if axes else None, "sets": {}}
    for label, path in sets:
        report["sets"][label] = measure(load(path), axes)
    if as_json:
        print(json.dumps(report, indent=1))
        return
    head = ["set", "rows", "signatures", "typed", "strata", "cover"] + (["cells"] if axes else []) + ["results"]
    print("%s%s" % (CLASSIFIER, "  axes " + axes.function if axes else "  no axes declared"))
    print("\t".join(head))
    for label, m in report["sets"].items():
        line = [label, str(m["rows"]), str(m["signatures"]), "%d of %d" % (m["typed"], m["typed_declared"]),
                "%d of %d" % (m["strata"], m["strata_declared"]), str(m["cover"])]
        if axes:
            line.append("%d of %d" % (m["cells"], m["cells_declared"]))
        line.append(" ".join(m["results"]) if len(m["results"]) <= 6 else "%d classes" % len(m["results"]))
        print("\t".join(line))


if __name__ == "__main__":
    main(sys.argv[1:])
