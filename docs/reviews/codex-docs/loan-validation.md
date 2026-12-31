# The loan view passes the check that the skinning guide shows failing

**Confusion when learning to diagnose missing bindings.** Guide and examples at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux CLI `linux-v0.3.0` at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. Copy Loan.xlsx and loan-desk.dnaview.json from `docs/guide/skinning/examples` to a fresh folder. Put the released CLI on PATH.
2. Follow “A view document” in `docs/guide/skinning/index.html` and run `dnacalc skin validate loan-desk.dnaview.json --workbook Loan.xlsx`. Immediately check `echo $?`.
3. Run `dnacalc skin anchors Loan.xlsx` and find Loan!B2.

**Observed** — The guide’s transcript shows exit 2 and says the workbook has no anchor ending in 0002. The command actually exits 0 with `bindings: 5`, `bindings_checked: 5` and `valid: true`. Loan!B2 already has exactly that anchor.

**Expected** — The earlier binding section says Loan.xlsx already has all six anchors. The example should make clear that this pair of downloads passes, and identify what needs to be absent in a separate test copy to see the refusal. There is no missing binding to repair in the supplied file.

**Reproduction** — 2/2 fresh copies and CLI processes, without running bind first.
