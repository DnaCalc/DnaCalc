# A text length stays at 4 until a full calculation gives 6

**After the source of `#N/A` changes, a formula can keep the old text length.** Paste Values makes the wrong number permanent. In the example below the rebuilt formula gives 6 and the copy still says 4. Running Calculate twice before copying did not help. [Calculate all formulas](../../../apps/dna-shell/src/workbook.rs#L526-L533) (Ctrl+Alt+F9) before copying gave 6 in both cells.

## Switch the reason for the error

1. In Automatic, enter `0` in A1, `=IF(A1,REGEXEXTRACT("Owl","[0-9]+"),NA())` in B1 and `=LEN(VALUETOTEXT(B1,1))` in C1. B1 shows `#N/A` and C1 gives 4.
2. Change A1 to `1`. The bird name has no digits, so B1 still shows `#N/A`. C1 should now count the two quotation marks too.
3. Copy C1 and paste **Values** into D1. Save as XLSX, reopen and rebuild. Repeat, calculating all formulas just before copying.

| Before copying | C1 when copied | C1 after rebuild | D1 after rebuild |
|---|---:|---:|---:|
| Let Automatic finish | **4** | 6 | **4** |
| Calculate all formulas | 6 | 6 | 6 |

The [recorded Windows Excel answers](../../../crates/calc-host/tests/fixtures/engine/ms-matchgrid-nomatch/excel.json#L3-L6) distinguish these two errors in separate cells. Both have code 7. With strict conversion, D5 contains `"#N/A"` and D6 contains `#N/A`. D8 measures 6 for D5. The [recording](../../../crates/calc-host/tests/fixtures/engine/ms-matchgrid-nomatch/scenario.json#L20-L38) switches between a match and no match. It never changes which error a single cell supplies while keeping the same code. The new test checks that DNA Calc's incremental and full results agree on that edit. No live Excel or browser run.

## The text depends on information the equality check ignores

[REGEXEXTRACT](../../../crates/calc-func/src/catalogue/text_format.rs#L1094-L1099) returns `#N/A` when there is no match. DNA Calc [marks errors the function creates](../../../crates/calc-func/src/catalogue/text_format.rs#L1030-L1039). [Strict conversion](../../../crates/calc-func/src/catalogue/text_format.rs#L681-L694) checks that mark before adding quotation marks. The mark on B1 changed in both directions as expected.

[The equality change](https://github.com/DnaCalc/DnaCalc/commit/758249538c6575c9bf8fb6942582c43305d6f43c) deliberately leaves this mark out of [value comparisons](../../../crates/calc-value/src/value.rs#L888-L905). [Recalculation](../../../crates/calc-engine/src/recalc.rs#L9940-L9976) uses that comparison to decide whether an input has changed. It checks the separate `is_written` flag too, but misses `is_error_with_reason`. This lets a [dependent formula](../../../crates/calc-engine/src/recalc.rs#L10011-L10036) [reuse its old answer](../../../crates/calc-engine/src/recalc.rs#L10107-L10118).

Adding `+0*A1` to C1 made it recalculate correctly. When `VALUETOTEXT` occupied a separate cell, adding `+0*A1` only to the final LEN still counted the old text. Putting the IF directly inside VALUETOTEXT worked. The [ordinary and full commands](../../../apps/dna-skin-runtime/src/edits.rs#L128-L132) gave different lengths in both directions without any further edit.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh switched_error_length target/switched-error-length
```

The [case](cases/entry.rs#L3011-L3055) checks calculated results with no pending calculation and a literal in D1 after reopening. It passed on `cfef035fa`, the parent of the equality change. The final comparison failed on that change (`758249538`), on clean isolated master `e43000ac968d695622a168a3d4e59cb5481ccbc3` and again at `448c1aee7`, which added only benchmarks. Linux x86-64, Classic's workbook port.

In 192 further trials on `e43000ac9`, 64 kept the previous length on editing and 32 of those saved it as a number. The other 32 ran a full calculation before copying. The 128 controls worked: concise conversion, a different error code, two no-match errors and an inline formula. On the parent all 192 worked. The equality change alone produced the same 192 unpacked files as `e43000ac9`.

Tested both directions, direct and indirect reads through `=B1`, Automatic and Manual with Calculate, reopening before editing, Undo and Redo. In the 32 differing pairs of XLSX files only the saved formula result and the pasted number differed. Rebuilding fixed every formula and changed none of the copies.
