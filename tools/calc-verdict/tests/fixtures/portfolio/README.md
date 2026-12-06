# Portfolio classifier reference

The reference implementation of the function test kit's classifier, version 1
(`dnacalc-portfolio-classifier/1`; specification `docs/reference/function-test-kit.md`; design
`docs/design/function-test-portfolio.md`, sections 3.1 and 4; bead dc-vluns). Python standard
library only. Run from this directory.

- `python3 classify.py [--axes <F>.axes.json] [--json] <label>=<file> ...` measures witness sets
  (version 1 or 2) and judge traces (`cargo xtask witness judge --trace`): rows, signatures, the
  typed range, the numeric strata of the arguments and, with an axes file, the regime cells, each
  held of declared.
- `python3 golden.py` rewrites `golden.json` from the cases listed in it: kinds, strata, result
  classes, BINOM.DIST's regime cells, and the measures of three pinned sets. A port of the
  classifier (calc-verdict's, and any other language's) reproduces every entry. It also writes
  `witness-set-2.vector.jsonl`, a `dnacalc-witness-set/2` file whose answers are made up to
  exercise the format (values version 1 could not hold, forms, an omitted argument, arrays,
  a second reading); a reader accepts it with the ids it holds and writes it back byte for byte.
- `python3 witness_set.py [--axes F] [--protected protected.tsv] [--formulas] [--json] <file>`
  reads a `dnacalc-witness-set/2` file and makes the four checks of a canary file
  (specification, section 8). `witness-set-2.schema.json` validates each line.

Axes files live beside the canary files, `crates/calc-func/tests/canaries/<FUNCTION>.axes.json`.
No Excel answers are read or written here.
