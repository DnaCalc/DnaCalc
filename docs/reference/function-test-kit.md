# The function test kit: classifier, axes and witness sets

This is the specification an implementation in any language follows to measure the range of a set
of function cases, as the per-function test portfolio defines it
([design](../design/function-test-portfolio.md), sections 3.1 and 4.1; bead dc-vluns). The
reference implementation is `tools/calc-verdict/tests/fixtures/portfolio/classify.py` (Python,
standard library only); `golden.json` beside it holds the vectors every port must reproduce. The
canary file format, `dnacalc-witness-set/2`, is section 8 (PF.2a, dc-yd5jd); its JSON Schema is
`witness-set-2.schema.json` and its reference reader `witness_set.py`, both beside `classify.py`.

The classifier's identifier is `dnacalc-portfolio-classifier/1`. Every number it produces is
quoted with that identifier, and a change to anything below is a new version.

## 1. Values

The classifier reads arguments and results as typed values (the form of
`tools/calc-verdict/src/typed.rs`): a number by the 64 bits of its binary64 value, text by its
UTF-16 code units, a logical, one of the fourteen worksheet errors, an empty cell, an omitted
argument, or an array of such scalars with its rows and columns. Version 1 witness sets and judge
traces are read too: there a string of `0x` and 16 hex digits is a number and any other string is
text, `null` is an empty cell, and errors carry Rust variant names (`Div0`), which map to the wire
names below by inserting `_` before inner capitals and lowering (`GettingData` is
`getting_data`; `NA` is `na`).

The fourteen errors, by wire name and Excel's display text:

| Wire name | Excel | Wire name | Excel |
|---|---|---|---|
| `null` | `#NULL!` | `busy` | `#BUSY!` |
| `div0` | `#DIV/0!` | `getting_data` | `#GETTING_DATA` |
| `value` | `#VALUE!` | `spill` | `#SPILL!` |
| `ref` | `#REF!` | `calc` | `#CALC!` |
| `name` | `#NAME?` | `field` | `#FIELD!` |
| `num` | `#NUM!` | `blocked` | `#BLOCKED!` |
| `na` | `#N/A` | `connect` | `#CONNECT!` |

## 2. Kinds

Every argument has one of twelve kinds:

| Kind | Value |
|---|---|
| `number` | any number |
| `logical` | TRUE or FALSE |
| `text-empty` | text of length 0 |
| `text-numeric` | text that as a whole matches ` *[+-]?([0-9]+(\.[0-9]*)?\|\.[0-9]+)([eE][+-]?[0-9]+)? *` (ASCII digits and spaces only, no locale; a trailing line feed does not match) |
| `text-other` | any other text |
| `blank` | an empty cell |
| `missing` | an omitted argument |
| `error` | any of the fourteen errors |
| `array-1x1`, `array-row`, `array-column`, `array-2d` | an array of one cell, one row, one column, or more than one of each |

Where a function's axes file declares more forms than `cell`, a kind written as a literal in the
formula is a separate kind, `<kind>@literal` (section 6). A formula has no literal for an empty
cell and an omitted argument has no form, so `blank` and `missing` never carry `@literal`: there
are ten literal kinds.

A **signature** is the arity and the kind of each argument, in order.

## 3. Numeric strata

Every number falls in one of 18 strata: `+0`, `-0` (by the sign bit), or `neg/<band>` and
`pos/<band>` for its magnitude `a`:

| Band | Condition, first that holds |
|---|---|
| `subnormal` | `a < 2^-1022` |
| `below-1` | `a < 1` |
| `one` | `a = 1` |
| `non-integer` | `a` is not an integer |
| `int-below-2^31` | `a < 2^31` |
| `int-2^31-2^53` | `a < 2^53` |
| `2^53-2^1000` | `a < 2^1000` |
| `from-2^1000` | otherwise |

A NaN is `nan` and an infinity `neg/infinite` or `pos/infinite`; these are none of the 18. Excel's
arguments are finite, but a reading can carry them: Excel answered `ROUND(0x7fefffffffffffc0,
-307)` with the bits `7ff005419221015d` (row `w111roundendpoint-ROUND-03013` of the pinned ROUND
set).

A **result class** is the stratum of a numeric result, `error:<wire name>` for an error, and the
kind otherwise.

## 4. The measures

For a set of rows of one function:

- **rows**: their number.
- **signatures**: distinct signatures.
- **typed range**, held of declared. Held: the distinct triples (kind, position, kind of the
  argument there), (error, position, wire name) for every error argument, and (pair, i, kind at i,
  j, kind at j) for every two positions `i < j`. Declared: `A * K + A * 14 + C(A, 2) * K^2`, where
  `A` is the arity of the axes file, or the largest arity among the rows when there is none, and
  `K` is 12, or 22 when the axes file declares the literal form (the ten literal kinds of section
  2). In a variadic file the positions are the declared ones (section 5). Every kind is a
  possible input at every position, so the declared range can be held in full.
- **strata**, held of declared: distinct (position, stratum) of the numeric arguments among the
  18, of `A * 18`. This stands in for regime cells until the function has an axes file.
- **regime cells**, held of declared, when an axes file exists (section 5): the distinct declared
  cells the rows occupy, of the declared cells. A row is placed in a cell only when every argument
  has the kind the axes file names for its position.
- **result classes held**: listed, not counted against a declaration.

Adding rows to what is held raises none of these, so depth cannot pass for range.

## 5. Axes files

A function's regimes are declared in `crates/calc-func/tests/canaries/<FUNCTION>.axes.json`:

```
{
 "format": "dnacalc-axes/1",
 "function": "BINOM.DIST",
 "aliases": ["BINOMDIST"],
 "arity": 4,
 "inputs": ["number", "number", "number", "flag"],
 "forms": ["cell"],
 "let": [["k", "floor(a1)"], ["n", "floor(a2)"], ...],
 "axes": [{"name": "k against n", "strata": [["k<0", "k < 0"], ..., ["above mode", "true"]]}, ...],
 "unreachable": [{"where": {"k against n": "below mode", "p": "p=0"}, "reason": "..."}, ...]
}
```

- `inputs` names, per position, the kind the function computes on: `number`, or `flag`, which
  takes a number or a logical (TRUE as 1, FALSE as 0). The arguments are `a1` to `aN`.
- `variadic` (optional, default `false`): rows may have any number of arguments, as SUM's do.
  `arity` (at least 2) then counts the classified positions: the first `arity - 1` arguments, and
  from `arity` arguments on the last one; the arguments between count toward the signature only.
  A row of fewer arguments has fewer positions. A row has a regime cell when every argument has
  the kind of its position's input (the last input for the arguments between), and its names are
  `a1` on for the positions it has, `count` (the number of arguments), `total` and `product`
  (their sum and product, taken left to right in binary64, so either may be infinite or, for a
  product, 0 or NaN), `least`, `greatest`, `largest` and `smallest` (the greatest and the least
  magnitude). Every comparison with a NaN is false. A condition that names an `a` the row does not have is an error, so guard
  it with `count` and `and`.
- `let` defines names in order; each expression may use the arguments and the names before it.
- Each axis lists its strata in order. A row's stratum on the axis is the first whose condition
  holds; the last condition is normally `true`, and a row that no condition holds is an error in
  the file.
- The declared cells are every combination of one stratum per axis, less every combination that
  matches an `unreachable` entry. An entry names a stratum for some of the axes and matches every
  cell that has those strata; its `reason` says why no input reaches it.

**The expression language.**

```
expr    := or
or      := and ("or" and)*
and     := not ("and" not)*
not     := "not" not | compare
compare := sum (("<" | "<=" | ">" | ">=" | "==" | "!=") sum)?
sum     := product (("+" | "-") product)*
product := unary (("*" | "/") unary)*
unary   := "-" unary | atom
atom    := number | name | "true" | call | "(" expr ")"
call    := ("floor" | "abs" | "sqrt" | "min" | "max" | "pow2") "(" expr ("," expr)* ")"
```

A `number` is `[0-9]+(\.[0-9]*)?([eE][+-]?[0-9]+)?` or `\.[0-9]+([eE][+-]?[0-9]+)?`, read to
the nearest binary64; a `name` is `[A-Za-z_][A-Za-z0-9_]*` other than `and`, `or`, `not` and
`true`; spaces, tabs, carriage returns and line feeds between tokens are ignored. Every other character
is an error.

Values are numbers or truth values, and they never mix: arithmetic, comparisons and the functions
take numbers; `and`, `or` and `not` take truth values; a `let` must give a number and a stratum's
condition a truth value. Arithmetic is binary64 with rounding to nearest, ties to even. `floor`
and `abs` are exact; `sqrt` is correctly rounded and an error for a negative number; `pow2(e)` is
exactly `2^e` for an integer `e` from -1074 to 1023 and an error otherwise; `min` and `max` take
two or more numbers and return the first least or greatest (so `min(-0, 0)` is -0). `and` and
`or` evaluate left to right and stop as soon as the answer is known. A chained comparison
(`a < b < c`), division by zero and an unknown name are errors. Any error is an error in the
axes file, never a stratum. These rules give the same cell on every platform that has IEEE 754
binary64.

## 6. Forms

An axes file whose `forms` is `["cell", "literal"]` declares that the function coerces an
argument differently when it is written in the formula than when it stands in a cell (SUM counts
the literal `"1"` and skips a cell holding the text `1`). Rows then carry, per argument, the form
it was asked in, and the ten literal kinds join the twelve. Without that declaration a row's forms
are not part of its kinds. The default, `["cell"]`, is how the reading path places arguments.

An array argument's cell form is a worksheet range; its literal form is an array written in the
formula, which the reading path asks as an array expression (touchstone/1 `mRxC`). A literal text
or logical is asked with `S` or `B`; touchstone/1 has no token that writes a number or an error in
the formula (dc-p0pvr).

DnaCalc's version 1 tokens say the form themselves: `{"literal": token}` was written in the formula,
`{"range": token}` is a range, a plain list is an array expression, and any other token a value in a
cell. A version 2 reader turns `forms` into those tokens and a writer takes `forms` from them.

## 7. The reference and its vectors

```
python3 classify.py [--axes <F>.axes.json] [--json] <label>=<file> ...
python3 golden.py          # rewrites golden.json from the cases in golden.py
```

`golden.json` holds, for a fixed list of values and rows, the kind, the stratum, the result class
and, for BINOM.DIST's axes file, the regime cell. A port reproduces every entry.

## 8. Witness sets, version 2

A canary file, and any other set of Excel's answers for one function, is `dnacalc-witness-set/2`:
UTF-8, one JSON object per line, LF line ends. Line 1 is the header; every further line is one row,
in the file's order (for a canary file, the canary order). `witness-set-2.schema.json` validates
each line (the header against `#/$defs/header`, a row against `#/$defs/row`).

**Header.** `format` (`"dnacalc-witness-set/2"`), `function` (Excel's name), `aliases` (names Excel
answers identically, which share the file), `readings` (below), and `profile` (`"canary/1"` for a
canary file). A canary file adds `classifier` (`dnacalc-portfolio-classifier/1`), `axes` (the
SHA-256 of the axes file's bytes, or absent without one), `selection` (`seed`, `tool`, `evidence`:
the selection seed, the selector's revision, the evidence revision it read) and `coverage`:
`rows`, `signatures`, `typed`, `typed_declared`, `strata`, `strata_declared`, `cells` and
`cells_declared` (with an axes file), each as section 4 defines it, and `holes`: every declared
item no row holds (`kind <i> <kind>`, `error <i> <error>`, `pair <i> <kind> <j> <kind>`,
`stratum <i> <stratum>`, `cell <stratum> | <stratum> | ...`, positions from 0), grouped by why:
`[{"reason", "what": [items]}]`.

**Readings.** Each is `{"id", "excel_build", "os", "bitness", "cpu": {"vendor", "family", "model",
"brand"}, "capture_date", "excel_key", "invocation", "provenance"}`; only `id` is required, and a
fact not recorded is absent, never `null`. `excel_key` is the Excel key of the smart-fuzzer plan
(section 5.1, 64 hex digits). `invocation` is the context Excel was asked in, with the fields
`input_transport`, `input_sheet_state`, `locale`, `decimal_separator`, `thousands_separator`,
`date_system`, `compatibility_version`, `calculation_clock` (the bits of NOW() in that session, 16
hex digits), `addins_open`, `defined_names` and `cell_layout`, all strings. Rows asked in different
contexts belong to different readings.

**Rows.** `{"id", "args", "forms", "expected", "reading", "other", "why", "provenance"}`:

- `args`: the arguments in the typed form of section 1, `{"missing": true}` for an omitted one:
  `{"number": "<16 hex digits>"}`, `{"text": "<4 hex digits per UTF-16 code unit>"}`,
  `{"logical": true}`, `{"error": "<wire name>"}`, `{"empty": true}`, `{"array": {"rows", "columns",
  "cells"}}` with scalar cells in row-major order. Hex digits are lowercase.
- `forms` (optional): one per argument, `cell` (a value in a cell, an array in a range) or
  `literal` (written in the formula). Absent means every argument stood in a cell.
- `expected`: Excel's answer in the typed form (never missing); `reading`: the id of a reading in
  the header.
- `other` (optional): further readings of the same invocation, each `{"reading", "expected"}`.
- `why`: reasons from a closed list: `pair`, `cell`, `edge:<axis stratum>`, `random`,
  `regression` (the row once differed from Excel), `representative` (of a discrepancy cluster),
  `conflict`, `class-sensitive`, `lesson:<name>`, `note:<Handbook note id>`, `usage`.
- `provenance` (optional): DnaCalc's bookkeeping (`bead`, `commit`, `locator`); a reader may ignore it.
- `id`: the first 16 hex digits of the SHA-256 of the RFC 8785 canonical JSON of
  `{"function": <header function>, "args": <args>, "forms": <forms, or "cell" per argument>,
  "context": <the reading's invocation, or {}>}`. Identity survives reordering and recomputes from
  the row.

A row holds no formula: the reader renders `=F(A1,A2,...)` with the cells' values, or the literals,
from the function, the arguments and their forms. A row holds no engine output either.

**Checks.** A reader of a canary file makes four, and a file that fails one is not a canary file:

1. the header's `coverage` recomputes from the rows (section 4, the named classifier and axes);
2. every row's `id` recomputes;
3. every row's `reading`, and every `other` reading, is listed in the header; a reading without an
   `excel_key` is reported (the key comes with the smart-fuzzer capture runner, dc-t0kqx);
4. no protected identity is missing: `crates/calc-func/tests/canaries/protected.tsv` (function,
   row id, reason; append-only) names the rows a canary file must keep. DnaCalc's selector
   (`cargo xtask fuzz canary select`) appends every protected row it keeps when it writes a
   function's canary file, and keeps every row listed there.

```
python3 witness_set.py [--axes <F>.axes.json] [--protected protected.tsv] [--formulas] <file>
```
