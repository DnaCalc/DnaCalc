"""Reference reader of `dnacalc-witness-set/2` (dc-yd5jd, PF.2a).

Specification: docs/reference/function-test-kit.md, section 8; schema witness-set-2.schema.json.
Standard library only.

    python3 witness_set.py [--axes <F>.axes.json] [--protected protected.tsv] [--formulas] [--json] <file>

Reads the file, makes the four checks of a canary file (the header's coverage recomputes, every
row id recomputes, every reading is listed and keyed, no protected identity is missing) and prints
what it found; with --formulas, every row as a worksheet formula with Excel's answer. Exits 1 when
a check fails.
"""
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import classify  # noqa: E402  (beside this file)

FORMAT = "dnacalc-witness-set/2"
HEADER = {"format", "profile", "function", "aliases", "readings", "classifier", "axes", "selection",
          "coverage"}
READING = {"id", "excel_build", "os", "bitness", "cpu", "capture_date", "excel_key", "invocation",
           "provenance"}
INVOCATION = {"input_transport", "input_sheet_state", "locale", "decimal_separator",
              "thousands_separator", "date_system", "compatibility_version", "calculation_clock",
              "addins_open", "defined_names", "cell_layout"}
ROW = {"id", "args", "forms", "expected", "reading", "other", "why", "provenance"}
WHY = {"pair", "cell", "random", "regression", "representative", "conflict", "class-sensitive",
       "usage"}
WHY_NAMED = ("edge:", "lesson:", "note:")
COVERAGE = ("rows", "signatures", "typed", "typed_declared", "strata", "strata_declared", "cells",
            "cells_declared")
DISPLAY = {"null": "#NULL!", "div0": "#DIV/0!", "value": "#VALUE!", "ref": "#REF!",
           "name": "#NAME?", "num": "#NUM!", "na": "#N/A", "busy": "#BUSY!",
           "getting_data": "#GETTING_DATA", "spill": "#SPILL!", "calc": "#CALC!",
           "field": "#FIELD!", "blocked": "#BLOCKED!", "connect": "#CONNECT!"}


class FileError(ValueError):
    pass


def canonical(obj):
    """RFC 8785 canonical JSON for what a witness set holds: objects with ASCII keys, arrays,
    strings, booleans, null and integers."""
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def row_id(function, args, forms, context):
    doc = {"function": function, "args": args, "forms": forms or ["cell"] * len(args),
           "context": context}
    return hashlib.sha256(canonical(doc).encode("utf-8")).hexdigest()[:16]


def known(node, fields, where):
    if not isinstance(node, dict):
        raise FileError("%s: an object is required" % where)
    extra = sorted(set(node) - fields)
    if extra:
        raise FileError("%s: unknown field %s" % (where, extra[0]))


def read(path):
    """The header and the rows of a version 2 file, each row checked for shape and id."""
    with open(path, encoding="utf-8", newline="") as f:
        lines = f.read().split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    header = json.loads(lines[0])
    known(header, HEADER, "header")
    if header.get("format") != FORMAT:
        raise FileError("header: format is not %s" % FORMAT)
    readings = {}
    for i, r in enumerate(header["readings"]):
        known(r, READING, "readings[%d]" % i)
        inv = r.get("invocation", {})
        known(inv, INVOCATION, "readings[%d].invocation" % i)
        if any(not isinstance(v, str) for v in inv.values()):
            raise FileError("readings[%d].invocation: facts are strings" % i)
        readings[r["id"]] = r
    rows = []
    for n, line in enumerate(lines[1:], start=2):
        row = json.loads(line)
        where = "line %d" % n
        known(row, ROW, where)
        for r in [row["reading"]] + [o["reading"] for o in row.get("other", [])]:
            if r not in readings:
                raise FileError("%s: reading %s is not listed" % (where, r))
        forms = row.get("forms")
        if forms is not None and (len(forms) != len(row["args"]) or
                                  any(f not in ("cell", "literal") for f in forms)):
            raise FileError("%s: forms are cell or literal, one per argument" % where)
        if not row.get("why"):
            raise FileError("%s: a row gives at least one reason" % where)
        for reason in row["why"]:
            named = [p for p in WHY_NAMED if reason.startswith(p) and len(reason) > len(p)]
            if reason not in WHY and not named:
                raise FileError("%s: %r is not a reason of the closed list" % (where, reason))
        values = [classify.typed(a) for a in row["args"]]
        expected = classify.typed(row["expected"])
        if expected[0] == "missing":
            raise FileError("%s: a result is never missing" % where)
        context = readings[row["reading"]].get("invocation", {})
        computed = row_id(header["function"], row["args"], forms, context)
        if computed != row["id"]:
            raise FileError("%s: id %s differs from %s, the id its content gives"
                            % (where, row["id"], computed))
        rows.append((row, values, expected))
    return header, rows


def show(value, literal=False):
    """A value as Excel shows it in a cell, or writes it as a literal in a formula."""
    k = value[0]
    if k == "number":
        x = value[1]
        return repr(x) if x == x and abs(x) != float("inf") else "%016x" % value[2]
    if k == "text":
        t = "".join("\\u{%04x}" % ord(ch) if ord(ch) < 0x20 or 0xd800 <= ord(ch) < 0xe000 else ch
                    for ch in value[1])  # control characters and lone surrogates, escaped for display
        return '"%s"' % t.replace('"', '""') if literal else t
    if k == "logical":
        return "TRUE" if value[1] else "FALSE"
    if k == "error":
        return DISPLAY[value[1]]
    if k in ("blank", "missing"):
        return ""
    rows, cols, cells = value[1], value[2], value[3]
    return "{%s}" % ";".join(",".join(show(cells[r * cols + c], True) for c in range(cols))
                             for r in range(rows))


def formula(function, values, forms):
    """The worksheet formula a row stands for: literals in the formula, cells as A1, A2, ..."""
    parts, cells = [], []
    for i, v in enumerate(values):
        form = forms[i] if forms else "cell"
        if v[0] == "missing":
            parts.append("")
        elif form == "literal":
            parts.append(show(v, True))
        else:
            ref = "A%d" % (len(cells) + 1)
            parts.append(ref)
            cells.append("%s=%s" % (ref, show(v)))
    return "=%s(%s)" % (function, ",".join(parts)), cells


def protected_ids(path, function, aliases):
    names = {function} | set(aliases)
    ids = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if parts[0] in names and len(parts) >= 2:
                ids.append(parts[1])
    return ids


def check(path, axes=None, protected=None):
    """The four checks of a canary file; returns (report, failures)."""
    header, rows = read(path)  # checks 2 and 3 (shape, ids, listed readings)
    failures = []
    report = {"function": header["function"], "rows": len(rows)}
    measured = classify.measure([(v, row.get("forms"), e) for row, v, e in rows], axes)
    report["coverage"] = {k: measured[k] for k in COVERAGE if k in measured}
    written = header.get("coverage")
    if written is not None:
        for k, v in report["coverage"].items():
            if written.get(k) != v:
                failures.append("coverage %s: the header says %s, the rows give %s"
                                % (k, written.get(k), v))
        c = report["coverage"]
        holes = (c["typed_declared"] - c["typed"] + c["strata_declared"] - c["strata"]
                 + c.get("cells_declared", 0) - c.get("cells", 0))
        listed = sum(len(h["what"]) for h in written.get("holes", []))
        if "holes" in written and listed != holes:
            failures.append("holes: %d listed, the rows leave %d" % (listed, holes))
    if axes is not None and header.get("axes") is not None:
        with open(axes.path, "rb") as f:
            digest = hashlib.sha256(f.read()).hexdigest()
        if digest != header["axes"]:
            failures.append("axes: the header names %s, the file is %s" % (header["axes"], digest))
    used = {row["reading"] for row, _, _ in rows} | {
        o["reading"] for row, _, _ in rows for o in row.get("other", [])}
    report["readings_without_excel_key"] = sorted(
        r["id"] for r in header["readings"] if r["id"] in used and "excel_key" not in r)
    if protected is not None:
        ids = {row["id"] for row, _, _ in rows}
        missing = [i for i in protected_ids(protected, header["function"], header.get("aliases", []))
                   if i not in ids]
        report["protected_missing"] = missing
        failures.extend("protected row %s is missing" % i for i in missing)
    return header, rows, report, failures


def main(argv):
    axes = protected = None
    if "--axes" in argv:
        i = argv.index("--axes")
        axes = classify.Axes(argv[i + 1])
        axes.path = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    if "--protected" in argv:
        i = argv.index("--protected")
        protected = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    files = [a for a in argv if not a.startswith("--")]
    status = 0
    for path in files:
        try:
            header, rows, report, failures = check(path, axes, protected)
        except (FileError, KeyError, ValueError) as e:
            print("%s: %s" % (path, e))
            status = 1
            continue
        if "--formulas" in argv:
            for row, values, expected in rows:
                text, cells = formula(header["function"], values, row.get("forms"))
                print("%s\t%s\t%s\t%s\t%s" % (row["id"], text, " ".join(cells), show(expected),
                                              " ".join(row["why"])))
        if "--json" in argv:
            print(json.dumps({"file": path, **report, "failures": failures}, indent=1))
        else:
            print("%s: %s, %d rows; %s; readings without an Excel key: %s; %s" % (
                path, header["function"], len(rows),
                ", ".join("%s %s" % (k, v) for k, v in report["coverage"].items()),
                ", ".join(report["readings_without_excel_key"]) or "none",
                "; ".join(failures) or "every check holds"))
        status |= bool(failures)
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
