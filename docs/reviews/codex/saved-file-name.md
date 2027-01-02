# Save As leaves the old file name in the saved results

**The open workbook says 11 and reports no unsaved changes. A reader that takes the values from the new XLSX without recalculating gets zero.** Saving again under the new name corrects the file. Reopening and calculating in DNA Calc also gives 11. The formulas themselves are intact.

## One Save As is enough

1. In `Birds.xlsx`, use Automatic calculation. Put 11 in Sheet1!A1. Define `Robins` for the workbook as `=Sheet1!$A$1`.
2. Enter `=Sheet1!Robins` in B1, `=FORMULATEXT(B1)` in C1 and `=IF(EXACT(C1,"=Wren.xlsx!Robins"),B1,0)` in D1. This includes the count only when the displayed formula names the destination workbook.
3. Let calculation finish and save. Choose **Save As** and name the file `Wren.xlsx`. Keep a copy of those bytes. Wait for calculation to finish and save again without editing anything.

| File written | Live C1 | Live D1 | Saved C1 | Saved D1 |
|---|---|---:|---|---:|
| `Birds.xlsx` | `=Birds.xlsx!Robins` | 0 | `=Birds.xlsx!Robins` | 0 |
| First `Wren.xlsx` | `=Wren.xlsx!Robins` | 11 | **`=Birds.xlsx!Robins`** | **0** |
| Second `Wren.xlsx` | `=Wren.xlsx!Robins` | 11 | `=Wren.xlsx!Robins` | 11 |

The two copies of `Wren.xlsx` differ only in the saved values of C1 and D1 in `xl/worksheets/sheet1.xml`. B1 holds `[0]!Robins` and 11 in both. The old name in C1 is a result of FORMULATEXT, not a link to another workbook. Both files mark C1 and D1 with `ca="1"` for recalculation. [What Windows Excel saves and displays](excel-questions/formula-bar-text.md#which-file-name-does-save-as-leave-in-the-saved-results) remains open.

## The file goes out before the name changes

The [desktop command](../../../apps/dna-calc-desktop/src/app/files.rs#L216-L226) uses [Save As](../../../crates/calc-skin-host/src/file.rs#L57-L68). In Automatic, the [save policy](../../../crates/calc-host/src/session.rs#L2079-L2091) calls for [current calculated results](../../../crates/calc-host/src/save.rs#L216-L225). The [writer](../../../crates/calc-skin-host/src/file.rs#L189-L213) prepares and writes the bytes while the workbook is still `Birds.xlsx`. Only after success does it [change the file name](../../../crates/calc-host/src/session.rs#L919-L939), recalculate and mark the workbook saved. [FORMULATEXT](../../../crates/calc-engine/src/read.rs#L3416-L3418) now uses the [current file name](../../../crates/calc-engine/src/linked.rs#L260-L275) for `[0]`.

The old [FORMULATEXT disagreement](formula-bar-text.md) is repaired: the Formula Bar and C1 agree throughout. The repaired [Save during calculation](saving-birds.md) involved pending work. Here calculation had **already finished** before Save As. Waiting longer before that command cannot help.

The first save under a new name should write results valid for that name or omit the affected values. A failed write must still leave the original workbook's name and state intact. [Saving a different open workbook](../../../crates/calc-skin-host/src/file.rs#L137-L154) uses the same writer. I tested the displayed workbook.

## Code suggested the fault. TLC predicted the result before the workbook run

I chose the two possible write orders after reading the code. The [TLA+ model](cases/FileText.tla#L12-L28) records the name used by C1, the count and D1 on screen and on disk. Its check asks: **when no edits are outstanding, does the saved D1 agree with the calculated D1?** TLC did not read the Rust or discover the write order. It found this shortest violation of `Audit`:

| Command | Unsaved changes | Live triple | Saved triple |
|---|---|---|---|
| Start | No | Birds, 11, 0 | Birds, 11, 0 |
| Save As Wren | No | Wren, 11, 11 | Birds, 11, 0 |

The model permits Save As, Save, reopen without discarding edits, change 11 to 47, and calculate in full, each at most once. Each command finishes before the next. Writing the new results instead passed both the D1 check and equality of all three fields in **266 states**. This checks only the model within those bounds.

I replayed all 265 nonempty histories with `Wren.xlsx`, `Birds 1.xlsx` and `Robin's birds.xlsx`, and repeated them with `=Robins` and a matching unqualified check. On each build the model and controls agreed with 9,540 calculated readings across the live and rebuilt workbooks and all 1,590 saved triples. Of 1,104 histories ending with no unsaved changes, **270 still had old results**. Some ended with a calculation or a reopen after Save As, neither of which rewrites the file.

For the 612 histories ending in a write, I checked the XML. Both builds produced identical files part for part. Reading one set separately with openpyxl 3.1.5 using `data_only=True` gave zero in all 153 qualified Save As files: 48 instead of 11 and 105 instead of 47. All 117 later saves, 36 saves under the original name and 306 unqualified controls gave the expected values.

## Run the case

The [native case](cases/entry.rs#L4702-L4756) failed only its last comparison on fresh builds of clean isolated master `90c12ee026245dea44da0fbb7cec2100f29433fd` and `cb18d9bf803b337241d62c0ac3177a78beab0bfc`. It checks the saved results separately from calculated values and permits an omitted result on the first Save As. Native Linux, no desktop dialog or live Excel.

```sh
bash docs/reviews/codex/cases/entry.sh saved_file_name target/file-text-review
mkdir -p target/file-text-model
cp docs/reviews/codex/cases/FileText.{cfg,tla} target/file-text-model/
(cd target/file-text-model && tlc -workers 1 FileText.tla)
```

The [default configuration](cases/FileText.cfg) should fail `Audit`. In the copied configuration set `NewContext = TRUE` and add `INVARIANT Saved` to check both properties with the new name.
