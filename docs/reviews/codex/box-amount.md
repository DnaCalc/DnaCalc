# A text box linked to A2 shows and saves A3 instead

**Open · 2026-12-30 · DNA Calc**

After inserting a row, link an existing text box to the amount in A2. It shows **93 instead of 42**. A macro that doubles the displayed amount writes **186 instead of 84**. Reopening the file and rebuilding leaves both the wrong link and the wrong amount in place.

## Compare the order of two edits

Run the [paired cases](cases/box-amount.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh box-amount
```

1. On Data put 42 in A1 and 93 in A2. Add an unlinked text box away from row 1. Save an XLSM copy and reopen it.
2. Insert a blank row at the top. Set `t.Formula = "=Data!$A$2"` on the existing text box. In the control, link it to `=Data!$A$1` just before the insertion instead.
3. Enter `=A2*2` in B1. Set C1 to `CLng(t.Text) * 2`. Rebuild, read the link, text and both amounts, then save another XLSM copy, reopen, rebuild and read again.

| When linked | Link returned | Box text | B1 formula result | C1 written by macro |
|---|---|---:|---:|---:|
| Before insertion, live and reopened | `Data!$A$2` | 42 | 84 | 84 |
| After insertion, live and reopened | **`Data!$A$3`** | **93** | 84 | **186** |

**Expected:** both links designate 42. The [host command](../../../crates/calc-host/src/shapes.rs#L61-L67) says the shape shows the specified cell. The [existing tests](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/shapes_of_cells.txt#L1-L19) check changing the value and inserting *after* linking. Nothing moves after assigning A2 in the failing case.

Both interpreter and JIT requests gave the table on clean isolated master `c9239e7d044048ac07627ba47474ea29cbfec377`, Linux x86-64, Rust 1.94.1, en-US, default calculation, synthetic in-memory workbook, no random inputs. The runner reports two differences. No Excel run.

## The file itself points to A3

To keep a copy, set `DNACALC_ANSWERS` to an existing directory and `DNACALC_SAVED` to `after.xlsm` or `before.xlsm` for the command above. In both files `xl/worksheets/sheet1.xml` has A2 = 42, A3 = 93 and B1 = `A2*2` with 84. Only the failing file has 186 in C1. In `xl/drawings/dnaDrawing.xml` its `textlink` is `Data!$A$3` and the stored text is 93. The control saves A2 and 42.

In separate host checks the same-sheet error survived reopening in XLSX and XLSB, for insertions and deletions of rows and columns. Creating the box after the edit worked. With a previously unlinked box on a different sheet the live text was still wrong, but reopening restored the intended link. Unlike the [copied checkbox](copy-link.md), this needs no copy of a sheet. The box does not move into an inserted row (dc-nje6x). I found no earlier report of this link assignment.

**Hypothesis:** the [setter](../../../crates/calc-host/src/automation/drawing_facts.rs#L471-L477) stores the [current address](../../../crates/calc-host/src/shapes.rs#L2258-L2268), but the [reader](../../../crates/calc-host/src/chart.rs#L1345-L1368) applies the insertion again because the box came from the file. For an edit on the box's sheet, the [writer changes the stored drawing before moving it](../../../crates/calc-doc/src/save/chart/create.rs#L1089-L1107). That pass [moves the link as well](../../../crates/calc-doc/src/save/structural.rs#L1665-L1672). Check the age of the link separately from the age of its box.
