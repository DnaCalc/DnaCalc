# Formula Explorer review, lane wf4 (2026-12-02)

Read-only review of DnaCalc-w3 at `f39404a4f`, by reading the diffs and the code around them. I did not run cargo, the smoke suite or Excel: Excel statements are from documented behaviour, marked "not measured" where the code cites no witness.
I also read `66ecc0274` (the trace reaching the Explorer); it already fixed the hard-wired legacy form and missing function table of `7792da2ab`.

## High

**H1. The trace recorder does unbounded work and memory on the UI thread.**
`crates/calc-fml/src/eval/mod.rs:1255-1290`, `crates/calc-formula-kernel/src/parts.rs:296-342`
- `NodeRecorder::evaluated` clones a value for every node every time it runs. A LAMBDA body runs
  once per element, so `=MAP(SEQUENCE(1000000),LAMBDA(x,x*3))` records millions of nodes before
  `MAX_TRACE_STEPS` (120) is applied.
- `single_pass` then scans every recorded span for each listed step to compute depth, and `finish`
  scans every recorded node for each skipped plan node.
- Fix: cap the recorder (stop keeping nodes after N, set a `truncated` flag the note reports), and
  compute depth from the plan's distinct `traced_nodes()`, not from recorded events.

**H2. The trace draws what the design forbids: REDUCE's intermediate accumulators.**
`crates/calc-fml/src/eval/run.rs:1420`, `parts.rs:280-342`; rule in `FORMULA_EXPLORER_FUN.md:59`
- Every body node is shown on every invocation, so a REDUCE body lists each accumulator value.
  The same body text also repeats once per MAP/BYROW iteration with nothing saying which iteration.
- `EvaluatedNode` carries no call context, so a view cannot filter or group them.
- Fix: have the evaluator tell the observer when a LAMBDA body is entered and left, with the calling
  function and iteration index. Then suppress REDUCE internals, and show other bodies once
  ("ran N times") or grouped per iteration. Add a test that a REDUCE trace has no accumulator steps.

**H3. Detach offers rewrites that change what the formula means, against its own contract.**
`crates/calc-formula-host/src/detach.rs:7-10, 44-47, 122-156`
- The refusal list is a hand list of 16 names. Functions whose parameter must be a reference are not
  on it: COUNTIF/SUMIF/AVERAGEIF and the -IFS family, SUBTOTAL, AGGREGATE, RANK*, COUNTBLANK, the
  D-functions, TRIMRANGE. `=COUNTIF(A1:A99,">0")` becomes `=LET(in_A1_A99,{0;0;0},COUNTIF(in_A1_A99,">0"))`,
  which Excel answers with #VALUE! (not measured here).
- `@A1:A99` is rewritten to `@in_A1_A99`: intersection with the formula's row becomes "first element".
- A trim reference `A1.:.A99` is not matched as one reference; its two ends are replaced separately.
- A blank cell cannot be written in an array literal, so ISBLANK, COUNTA, AVERAGE and MIN over a
  range with blanks cannot be reproduced; the placeholder `0` hides that.
- Defined names and table references are left in place with no note, so the rewrite gives #NAME?.
- Fix: decide refusal from the catalogue (`parameter_class(index) == Reference`, which
  `compile.rs:1368` already uses) instead of a name list; refuse `@`, `TrimRangeExpr` and postfix
  `#` over a reference; list unresolved names as "still needs a workbook"; say in the offer that
  placeholders are 3 cells whatever the original size, and that blanks cannot be expressed.
- Tests prove only XLOOKUP, arithmetic, SUM and the refusal list. Add one per bullet above.

## Medium

**M1. The trace is a second evaluation, not the one whose result is shown.**
`crates/calc-formula-host/src/session.rs:1049-1058`, note text at `parts.rs:288`
- `calculate_text_traced` evaluates again, so RAND/NOW parts differ from the result above them, and
  VBA or add-in functions are called a second time.
- Fix: take the shown result from the traced pass when the trace is open, or say in the note that it
  is a fresh evaluation and volatile parts differ. Add a test with a fixed random source.

**M2. Showing a node now reads cells through the evaluation's own reader.**
`crates/calc-fml/src/eval/run.rs:1099-1116`
- For a reference of up to 4096 cells, `show_nodes` calls `value_of`/`values_of` for display, once per
  node per run of that node. These are reads the formula itself may never make (`=ROWS(A1:A9)`).
- I did not confirm whether they land in `Calculation.reads` or the reader's refusal state
  (`clear_refusal` at `run.rs:2242` shows it has one). Either would make a traced run differ.
- Fix: read display values after the evaluation through a separate reader, or prove with a test that
  reads and diagnostics are identical with and without tracing.

**M3. Save and open drop the 1904 and legacy toggles.**
`crates/calc-formula-host/src/workbench_file.rs:29-129, 171, 226-227`
- `export` ignores `trial.date_1904` and `trial.legacy`: the file is a 1900 workbook with a dynamic
  formula. With 1904 ticked the Explorer shows `=DATE(1904,1,2)` as 1; Excel opens the export as 1463.
- `import` refuses a 1904 workbook outright and always returns both toggles off.
- Fix: write the workbook's date system and the legacy cell form on export; read them on import.

**M4. The Rule Lab says "not held: the test was false" for rules it never tested.**
`crates/calc-formula-host/src/cf.rs:1324-1328, 1331-1337`
- Past `MAX_TESTED_CELLS`, with no scratch session (result over 20,000 cells) or with no condition,
  the step is `false` and becomes `Verdict::NotHeld`. A later Stop If True then never fires either.
- Fix: add `Verdict::NotTested` and draw it apart from "not held".
- `cf.rs:568` passes Stop If True for every kind, and `panels.rs:1063` offers the box for all.
  Excel's dialog does not offer it for data bars, colour scales and icon sets (not measured for a
  file that sets the flag). Fix: hide the box for those kinds, or measure and cite.

**M5. Compare can show a verdict that is no longer true, or not exact.**
`apps/dna-view-explorer/src/microscope.rs:23-29, 69-75`, `crates/calc-skin/src/microscope.rs:91-113`
- Editing the second formula without pressing Compare leaves the old verdict under the new text.
  Fix: clear `other_result` when either formula or a toggle changes.
- `+0` against `-0` says "Equal: the same stored double", yet the bits differ. Fix: say "equal in
  value (+0 and -0)" unless the bits are equal.
- A NaN (the engine's overflow number is one, `calc-value/src/value.rs:789`) gives "Different:
  18446744073709551615 ulp apart". Fix: a `NotComparable` case.
- A text, error or array result shows nothing at all (line 71). Fix: say Compare needs two numbers.

**M6. Tests that do not prove their claim.**
- `crates/calc-fml/src/eval/run/tests/trace.rs:86-95`: `skipped` matches by text, so a part that occurs twice (`=IF(TRUE,RAND(),RAND())`) is never reported skipped. Match by span.
- `trace.rs:132-134`: `drawn == 0` for `=IFERROR(4,1/0)` is vacuous; the formula has no RAND.
- No test for CHOOSE, IF with an array condition (both branches run), a body's run count under MAP, or the root of a final sum on the near-zero path (L1).
- Detach has no smoke case for the offer or the apply button. Rule Lab tests cover held, not held and stopped only.
- Smoke cases depend on state earlier cases leave (comments added in `c967f8228`). Fix: each case sets the format and both toggles it needs.

## Low

- **L1.** `run.rs:1250-1259` then `:1420`: when the near-zero guard skips, the root node is shown only because `at += skip` lands on the marked instruction. Fix: a test for `=1-1` and `=0.5-0.4-0.1`.
- **L2.** `calc-func/src/format/mod.rs:1892-1905`: `cell_section` picks the section beside the renderer, not in it; the text rule is a copy of `render_text_of_text` (`:2313`). Fix: the renderer returns the index it used. Text under `0;"t: "@` lights nothing; Excel's rule there is not measured.
- **L3.** `specimen.rs:40-52`: text is rendered from a localized code, colour and sections from invariant English tokens, so a localized colour name could render without its colour.
- **L4.** `calc-skin/src/microscope.rs:63-70`: the neighbours of 0 are subnormals, which Excel cannot store; say so. "Excel shows" is the General text, not the 15-digit display the design names (`FORMULA_EXPLORER_FUN.md:81`).
- **L5.** `detach.rs:307-320`: sheet names differing only in punctuation (`'A-B'`, `'A B'`) give the same LET name, which LET rejects. `:132-136`: a qualified function call is refused as "built with a reference operator". `:163`: `dedup` removes adjacent repeats only.
- **L6.** `apps/dna-onecalc/src/surface.rs:1509`: the offer parses the formula two or three times on every keystroke. Fix: parse once, behind a memo.
- **L7.** `apps/dna-view-explorer/src/lib.rs:72-79`: the view subtracts 1462 from the clock itself. Fix: send the 1900 serial and let the host apply the date system.
- **L8.** `shown.rs:592-596`: an error result has blank text in its Rule Lab row. "Held: the rule gave the cell its look" is wrong when an earlier rule already set that property.
- **L9.** `shown.rs:470`: the specimen is computed on every evaluation, with no cap on the number of codes.

## Good

- Format lab: every text, section index and colour on the wire comes from calc-func; the panel only draws, and the challenge is a plain string match. Unshowable values are refusals, not guesses.
- Rule Lab: verdicts are recorded in the same loop that builds the looks, so the trace cannot disagree with what is drawn; list order is priority order; the view is capped at 200 cells.
- Microscope: built only from the wire bits and the engine's formatted text; ordinal arithmetic is in `i128` and cannot overflow; the near-zero snap cases are in the smoke suite.
- Trace core: marks are made at compile time and cost nothing on cached plans. Operands run left to right before the operation; lazy argument blocks are never re-entered (`run.rs:2235`); a resumed instruction is shown once. Only IF, CHOOSE, IFERROR and IFNA are lazy; IFS and SWITCH stay eager.
- Toggles: both ride on `Trial`, reach compile and formatting through one function (`in_context`), and are saved with the draft. The host test covers both date systems and both forms.
- Detach: nothing changes until the click; the rewrite and every input are shown first; splicing is by UTF-16 span from the back, and I found no overlapping spans and no panic path.
