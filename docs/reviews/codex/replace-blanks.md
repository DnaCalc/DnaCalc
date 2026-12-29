# Replacing blanks in B2:B3 changes the sum of A1:A2

**Open · 2026-12-29 · DNA Calc**

A macro fills missing amounts in one column. DNA Calc also puts the replacement in unrelated cells, including an input to a different total. Saving a copy and opening it again keeps the extra amounts and the wrong total.

## Reproduce

On a new worksheet enter 5 in A1, 8 in B2 and `=SUM(A1:A2)` in C1. The result is 5. Run `Range("B2:B3").Replace "", 7, xlWhole`.

| Case | A2, B1 and C2 (outside the request) | B2 and B3 | C1 |
|---|---|---|---:|
| Expected | All empty | 8 and 7 | 5 |
| Actual | All 7 | 8 and 7 | 12 |
| After SaveCopyAs and reopening the XLSM | All 7 | 8 and 7 | 12 |
| Control: put `note` in C3 before Replace | All empty | 8 and 7 | 5 |

[Microsoft's Range.Replace](https://learn.microsoft.com/en-us/office/vba/api/excel.range.replace) limits replacement to cells within the specified range. The [recorded column example](../../../crates/calc-host-vba/tests/fixtures/real-macros-9/excel.tsv) (question 25) includes the row just below the used area. That explains B3. None of A2, B1 or C2 belongs to B2:B3. Widening the request to B1:B3 also leaves A2 and C2 alone.

Run from DnaCalc with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh replace-blanks
```

The [case](cases/replace-blanks.txt) reads A2/B1/C2/B2/B3/C1. The [driver](cases/macros.sh) uses the ordinary macro tests' in-memory workbook, en-US, automatic calculation. The control passes and both checks without the note fail for both interpreter and JIT requests. Reproduced on an isolated clean build of master `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`. No live Excel run.

## Where the selection grows

`crates/calc-host/src/automation/range_edits.rs:379–398` intersects B2:B3 with the used area A1:C2. This leaves B2 alone. The blank search via `automation/range_facts.rs:180–190` uses Go To Special's rule for a single selection: `crates/calc-host/src/special_cells.rs:206–208,300–322` searches the entire used area. Replace uses those results without restricting them to B2:B3 again. With the note, the intersection has two cells.

Check a range meeting the used area at one corner, a single nonempty cell (also changed outside blanks here), and a multiple-area range with just one area inside. A change to Go To Special itself could affect unrelated callers. Found while checking `cd4ef02c5` and `f6dfb2852`. The existing ranges and real-macro comparisons passed. I found no matching report in the tracker or prior reviews, including dc-3zb90 and dc-jiaqa.
