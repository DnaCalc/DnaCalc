# Renaming a tab and naming it back changes a formula

**A total of 11 and 29 becomes 22.** DNA Calc accepts `Kır` and `Kir` as separate worksheets, then reads the first one twice. Undo restores 40. Typing the original tab name back instead rewrites the formula and saves the wrong reference. The two site names differ only in the middle letter: `ı` (dotless, U+0131) and `i` (U+0069).

## Two tabs, two counts and one formula

1. Use two sheets in order, `Sheet1` and `Kir`. Put 11 in A1 of the first and 29 in A1 of the second. Enter `=A1+Kir!A1` in B1 of the first. It gives **40**.
2. Rename the first sheet to `Kır`. B1 gives **22**. The formula still reads `=A1+Kir!A1`. Both A1 cells are unchanged. Undo restores 40. Redo gives 22 again, even after a full calculation.
3. Rename the first sheet back to `Sheet1` by hand. Save, reopen and rebuild. The names and counts are back where they started, but B1 now says **`=A1+Sheet1!A1`** and gives **22**.

Neither rename targeted `Kir`. If two names cannot coexist, the rename should fail without changing the workbook. If both are accepted, the exact reference to `Kir` must keep reading its 29. [How Excel handles these tab names](excel-questions/two-site-tabs.md) is open. Excel measurements of defined names do not answer that question.

## The name check and the lookup disagree

[Rename Sheet](../../../apps/dna-shell/src/workbook/sheet_rename.rs#L84-L97) sends the typed name to the [workbook port](../../../crates/calc-skin-host/src/batch.rs#L1183-L1194). [The document checks uniqueness](../../../crates/calc-doc/src/edit.rs#L562-L574) using [Unicode case folding](../../../crates/calc-value/src/name_case.rs#L59-L75), which keeps `i` and `ı` separate. The [formula lookup](../../../crates/calc-engine/src/read.rs#L748-L766) scans in tab order. For **each** candidate it accepts the exact name or the same uppercase letters. Both names uppercase to `KIR`. An earlier uppercase match therefore wins before the lookup reaches the exact name.

The [formula binder](../../../crates/calc-fml/src/reference/bind.rs#L857-L860) and [SHEET with text](../../../crates/calc-engine/src/read.rs#L3453-L3456) use that lookup. So does [rewriting a formula on rename](../../../crates/calc-engine/src/structural.rs#L172-L188). When `Kır` changes back to `Sheet1`, [the rewrite](../../../crates/calc-fml/src/reference/transform.rs#L692-L710) decides that `Kir!` referred to the renamed tab and replaces it. The lookup mistake has become formula text. The earlier [SHEET repair](sheet-case.md) made two ways of finding a single tab agree. Here they agree on the wrong tab.

[Copy Sheet](../../../crates/calc-fml/src/reference/transform.rs#L711-L713) also asks which tab a reference names. Check whether copying the earlier tab redirects a reference to the later one.

## Changing the order changes which count wins

With `Kır` before `Kir`, `=Kir!A1` and `=INDIRECT("'Kir'!A1")` gave 11. Both versions of SHEET gave 1. Changing the second count to 53 did nothing. Changing the first to 7 changed both readings to 7. With `Kïr` or `Kİr` first, the same formulas followed the second count. DNA Calc refused `KiR` beside `Kir` and `Straße` beside `Strasse`.

In 48 trials I restored the opening name by hand, with and without reopening between renames, in both tab orders, with the formula on the renamed tab or on a third sheet. **16 trials changed the formula**, all with the other tab before the one the formula named. I checked the formula, both inputs and the result in all 96 files, saved with and without a further edit to I1. The same 16 pairs failed both ways.

In a separate summary sheet I compared adding the two named counts with summing across the same two tabs between empty boundary sheets. Moving the tabs reversed which count got doubled. With 7 and 53, the explicit sum before adding the row number gave **14 or 106**, while `SUM(Start:Finish!A1)` gave **60** in either order.

[Lean](cases/TabLookup.lean) proves when a first-match lookup in a two-tab model returns the intended second value for all counts. It takes the equality of the lookup keys as input. I tried all 24 orders of renaming, moving and editing each count, both starting orders, and three pairs (`Kir`/`Kır`, `Kıyı`/`Kiyi`, `Pinar`/`Pınar`) with separate controls. The model predicted all 90,720 readings in 288 runs, including Undo, Redo, full calculation with observed worker activity and reopening with one worker. In 900 of 2,592 states the explicit sum doubled one count. In 450 states the requested tab came second and the direct reference, SHEET, INDIRECT and MAP read the wrong tab. Of 10,080 results in 288 saved worksheets, 2,520 were wrong. All 1,440 sums across the boundary sheets were right. This is not specific to parallel calculation.

## Run the case

From the repository root on Linux with Rust 1.94.1, Bash and jq, then Lean 4.29.1 for the independent model:

```sh
bash docs/reviews/codex/cases/entry.sh two_site_tabs target/site-tab-review
lean docs/reviews/codex/cases/TabLookup.lean
```

The [native case](cases/entry.rs#L3944-L3993) fails comparing the restored formula and total on clean isolated master `601581c5ed829342441797eefad11657412945d4` and on `66102d6db340887231bcb829c1d278201c811a18`. `Kïr` is the control. The Lean file prints 96 histories, applied separately to each pair. These checks used the workbook commands on Linux. No browser or live Excel.
