# Renaming a heading changes which column the Total Row reads

**A working total changes from 29 to 11. Undo restores 29. Typing the original heading back leaves 11.** Change the intended count to 47 and the file still opens at 11. The same formula outside the table keeps reading the right column. Turning off Total Row before the rename also preserves the reference in this example.

## The smallest change is one heading

1. Put `Count` followed by one ordinary space in A1. Put `Robin` in B1, 11 in A2 and 29 in B2. Make A1:B2 a table with headers named `Birds`.
2. Turn on **Total Row**. Enter `=SUBTOTAL(109,Birds[Robin])` in A3 and F1. Both give 29, as does the default sum in B3.
3. Change B1 to `Count` with **no space**. Undo, then redo. Type `Robin` back in B1. In a second copy, turn off Total Row just for the change to `Count` and turn it back on before restoring `Robin`.
4. Change B2 to 47. Calculate in full, save and reopen.

| Stage | A3 visible during rename | A3 hidden during rename, then shown | B3 and F1 in both |
|---|---:|---:|---:|
| Start | 29 | 29 | 29 |
| Rename to `Count` | **11** | 29 | 29 |
| Type `Robin` back | **11** | 29 | 29 |
| Edit B2 and reopen | **11** | 47 | 47 |

The bad copy shows `=SUBTOTAL(109,[Count ])` in A3 even after `Robin` is back. The good copy shows `=SUBTOTAL(109,[Robin])`. Both tables still have the same two column IDs, names and counts. Neither table changed size during the heading edit. DNA Calc [distinguishes exact headings from trimmed ones](../../../crates/calc-host/tests/round_trip.rs#L25553-L25612). [What Excel for Windows does with these headings](excel-questions/resized-count.md#does-a-visible-total-follow-the-same-heading-as-a-hidden-one) is a separate question.

## The worksheet showed the switch first

The two ways of comparing spaces in the code suggested the example. I saw **29 → 11** in a native workbook before writing the [TLA+ model](cases/TotalHeading.tla). I then asked whether A3 still reads B whenever the total is visible. TLC reproduced the switch with `N` (rename). Asking only about the restored heading gave `N`, `R` (restore): **29 → 11 → 11**. In the model, matching the field itself instead of comparing the two trimmed headings passed both checks. Both versions finished in all 1,046 states. That covers only these six commands, each used once.

I replayed every order of rename and restore, hide and show, changing B2 to 47, and saving and reopening. Restore came after rename and show after hide. B2 started at 11 or 29. Each worksheet change included Undo and Redo. Each run ended with full calculation and an independent check on reopening the saved file.

* In **240 of 360 histories**, the total was visible at rename and switched to A. Equal counts hid the change in 84 until the next edit. All 120 hidden at rename kept B. All 29,640 calculated readings and the saved choice at each step agreed with the model and controls on both builds.
* Per build, 2,520 files held 5,040 headings, 5,040 inputs and 10,920 formulas and results. Of 1,176 files that lost the custom rule, 679 showed a wrong number, 336 had totals off and the rest still had equal counts. Every file matched its counterpart on the other build, part for part.
* For both starting counts I compared **hide, rename, restore** with **rename, restore, hide**. Only the table part differed. Swapping just the first column's saved rule in four scratch copies reversed all four outcomes. After showing totals and putting 47 in B2 and 53 in A2, A3 read 47 with the custom rule and 53 with the built-in sum. B3 and F1 stayed at 47.

## All eight functions can switch

Use 8, 11 and 14 in A2:A4 and leave A5:A6 empty. Put 23, 23, 29, 35 and 35 in B2:B6. Make A1:B6 the table and enter the formula in A7, changing the SUBTOTAL code. Sum changed from **145 to 33**, Average from 29 to 11 and both counts from 5 to 3. Max, Min, StdDev and Var also switched.

In 320 trials per build, all 48 with a visible plain SUBTOTAL and headings differing only in leading or trailing spaces saved the wrong result. The other 272 kept the right one. These included hiding totals, appending `+0` to the expression, using `Site Count` and `SiteCount`, and using `Counts` and `Count`. Reopening before restoring the heading made no difference. I checked 6,400 readings and all 1,600 saved formulas and results per build. All 320 file pairs matched.

## Why visibility matters

The [heading edit](../../../crates/calc-host/src/tables.rs#L2947-L2967) updates the [worksheet formula](../../../crates/calc-host/src/tables.rs#L944-L972) and [custom rule](../../../crates/calc-host/src/tables.rs#L1053-L1061). Only a [visible total cell](../../../crates/calc-host/src/tables.rs#L2977-L2989) passes the rewritten formula through the built-in function matcher. [Ordinary lookup](../../../crates/calc-fml/src/reference/structured.rs#L94-L104) tries the exact heading first. The [matcher](../../../crates/calc-host/src/tables.rs#L3089-L3126) drops spaces next to brackets before comparing. It mistakes the new reference to B for A's own sum.

[The table discards the custom formula](../../../crates/calc-host/src/tables.rs#L3004-L3022) and [generates a sum over A](../../../crates/calc-host/src/tables.rs#L1087-L1107). The file now has `totalsRowFunction="sum"` instead of `custom` and no `totalsRowFormula` for A. Changing B's name back has no reference left to update.

This extends the [earlier internal-space repair](../findings.tsv#L121). Typing a SUBTOTAL [directly under a table](../../../crates/calc-host/src/tables.rs#L2467-L2481) also reaches this matcher. The [Resize Table failure](resized-count.md) takes another path: an unchanged formula starts matching a new column.

## Run the case

The [worksheet case](cases/entry.rs#L4648-L4700) failed only its final comparison on a fresh build of clean isolated master `a68c978cf6c9e7080e8e8c7739b3364cc47e41e3` and on the earlier `eeed090fc` build. Only benchmark and tracker files differed. Native Linux workbook commands, no live Excel or browser.

```sh
bash docs/reviews/codex/cases/entry.sh total_heading target/total-heading
mkdir -p target/heading-model
cp docs/reviews/codex/cases/TotalHeading.{cfg,tla} target/heading-model/
(cd target/heading-model && tlc -workers 1 TotalHeading.tla)
```

The [default configuration](cases/TotalHeading.cfg) should fail `Agrees`. In the copied file, replace `Agrees` with `Restored` for the second trace. To check the alternative set `MatchField = TRUE` and list both invariants.
