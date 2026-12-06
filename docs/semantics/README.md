# How Excel calculates: the semantics atlas

The function catalogue and its banks answer "what does this function return for these
arguments". Many of Excel's subtle details belong to no single function: what a number can be,
how text becomes a number, which error wins, when a value is flushed, what an add-in sees. This
atlas is their home. Each topic states Excel's behaviour as claims, each claim backed by evidence
from running Excel, and says where our implementation stands. It is written to be tested against:
by DNA Calc, and by any other implementation that wants to match Excel.

Owner direction 2026-12-06: make every subtle calculation detail of Excel explicit, so that our
implementation and others can be tested against evidence derived from running Excel. Epic
dc-vs2xl holds the work.

## What belongs here

Behaviour that crosses functions or sits at a boundary:

- the value model: numbers, text, logicals, errors, blanks, arrays, references (what
  [CalcValue](../../crates/calc-value/CONTRACT.md) must be able to hold, and nothing more);
- the operators, coercion, comparison and collation;
- evaluation: order, laziness, error precedence, lifting, spills, recalculation;
- the boundaries a value crosses: typed entry, cell writes and reads (Value, Value2, Formula,
  xlSet), files, nested calls, the C API, VBA, Office.js.

Function-specific behaviour stays with the function (catalogue, banks, Handbook page). A topic
links to the functions it explains; a function page links to the topics it depends on.

## How a topic is written

One page per topic in this folder. Each page has:

1. **Claims**, each with a stable id (`NUM.SUBNORMAL.LITERAL`), one sentence, and a status:
   *measured* (Excel evidence named), *inferred* (follows from measured claims; say how),
   *open* (a question with its owning bead) or *contradicted* (kept, with what replaced it).
2. **Evidence** for each measured claim: the Excel build and CPU, the route used to ask
   (Touchstone batch, calc-probe workbook, XLL, VBA), and where the readings are. Raw readings go
   to CalcFunc-Evidence; the cases that pin a claim are kept as language-neutral canary fixtures
   (the format of [the per-function test portfolio](../design/function-test-portfolio.md)), so a
   Python, C# or C implementation can run them without our Rust.
3. **Our implementation**: matches, refuses or differs, with the code location and the test
   that pins it. A refusal is a gap with an owning bead, never a match.
4. **Open questions**, each with its bead.

Claims are never deleted. A claim that turns out wrong becomes *contradicted* and links to its
replacement; the Handbook keeps the same discipline.

## Where it goes

- The pages here are the working source. They are harvested in periodic batches into the
  Handbook's "How Excel calculates" part (handbook.dnacalc.com), as function notes are.
- Engine alignment runs through the tracker: a difference becomes a bead in the topic's epic; an
  Excel-backed fix stays even when it breaks older tests (the wrong tests are the to-do).
- The smart fuzzer reads the topics too: a boundary claim (for example "a computed subnormal
  reaches a function argument") becomes an argument form or a lesson in the recipe language.

## Topics

| Topic | Page | Existing material to fold in | Status |
|---|---|---|---|
| Numbers at the edges: subnormals, -0, overflow, NaN and infinity, `DBL_MAX`, literal cutoffs | [numbers-at-the-edges.md](numbers-at-the-edges.md) | [numeric cutoff 2026-04-27](../research/numeric-cutoff-and-exactness-2026-04-27.md); last-bit guide entries 34, 51, 53; quirks A006-A008; dc-1943 | started |
| Extended precision, double rounding and CPU classes | to write | [x87 in CalcFunc](../design/x87-in-calc-func.md); [last-bit guide](../research/last-bit-guide.md); the [x87 atlas](../x87-atlas/README.md) (dc-gj1cr) for the instructions themselves; dc-xado4 | material exists |
| Stored value, displayed value and comparison | to write | [display vs machine 2026-05-20](../research/display-vs-machine-numeric-boundary-2026-05-20.md); [separator formatting](../research/separator-formatting-2026-05-20.md); quirks A001-A004 | material exists |
| Coercion: text to number and date, logicals, blanks, errors | to write | [text-date coercion 2026-11-12](../research/text-date-coercion-2026-11-12.md); dc-3k5n; quirks A020-A025, G001-G005 | material exists |
| Comparison and collation | to write | [text casing 2026-05-20](../research/text-casing-2026-05-20.md); quirks T-series | material exists |
| Text values: UTF-16, lone surrogates, length limits | to write | quirks T001-T040 | backlog |
| Errors: kinds, propagation, which error wins | to write | quirks E001-E025 | backlog |
| Arrays, lifting and spills | to write | [array results](../design/FORMULA_EDITOR_AND_ARRAY_RESULTS.md); [parameter lifting](../reference/parameter-lifting.tsv); quirks Y-series | material exists |
| Formula entry and parsing | to write | [formula entry 2026-03-02](../research/formula-entry-2026-03-02.md) | material exists |
| Evaluation order, laziness, volatility, recalculation | to write | [VOLATILITY](../architecture/VOLATILITY.md); calc probes P01-P10 (calc-engine fixtures); quirks C-series | material exists |
| Dates, times and the 1900/1904 systems | to write | quirks D-series | backlog |
| Host boundaries: cell routes, files, C API, VBA, Office.js | to write | [hosting API](../architecture/HOSTING_API.md); dc-17spk | material exists |

The quirks ids refer to the 381 probes in
[the 2026-10 quirks inventory](../architecture/review-2026-10/pro/5-excel-quirks-answer.md), a
list of questions written without Excel. It is the atlas's backlog, not its evidence: a probe
enters a page only with readings.

The [quirks inventory readings](quirks-inventory.md) map all 381 probe IDs to
these topics and record the worksheet observations and remaining Excel
operations.
