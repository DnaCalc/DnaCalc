# The function test kit: classifier and axes, version 1

This is the specification an implementation in any language follows to measure the range of a set
of function cases, as the per-function test portfolio defines it
([design](../design/function-test-portfolio.md), sections 3.1 and 4.1; bead dc-vluns). The
reference implementation is `tools/calc-verdict/tests/fixtures/portfolio/classify.py` (Python,
standard library only); `golden.json` beside it holds the vectors every port must reproduce. The
canary file format (`dnacalc-witness-set/2`) is added to this document with PF.2a (dc-yd5jd).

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
formula is a separate kind, `<kind>@literal` (section 6).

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
  `K` is 12 times the number of forms the axes file declares (1 without one). Every kind is a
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
it was asked in, and the kinds double. The default, `["cell"]`, is how the reading path places
arguments.

## 7. The reference and its vectors

```
python3 classify.py [--axes <F>.axes.json] [--json] <label>=<file> ...
python3 golden.py          # rewrites golden.json from the cases in golden.py
```

`golden.json` holds, for a fixed list of values and rows, the kind, the stratum, the result class
and, for BINOM.DIST's axes file, the regime cell. A port reproduces every entry.
