# Remove Duplicates clears only half a record

**[Repaired](https://github.com/DnaCalc/DnaCalc/commit/19a9f2394aaf637b15cd93aec986d7f4d7a8116c).** DNA Calc now refuses to split the two records below and leaves both columns unchanged. The [review register](../findings.tsv#L421) reports the same refusal in Excel 16.0.20729. I checked DNA Calc on `30626b03a`. The results below describe the earlier builds.

**A site disappears but its 38 birds stay in the total.** Remove Duplicates accepts the edit and reports one record left. The count still totals 67 instead of 29, even after saving and reopening. Undo restores the site. Redo removes it again.

## Two records are enough

1. Enter site code `11` in both A1 and A2. In B1 enter `=SEQUENCE(2,1,29,9)`. The formula fills B1:B2 with 29 and 38. In D1 enter `=SUM(A1:A2)` and in D2 `=SUM(B1:B2)`.
2. Select **A1:B2** explicitly. Choose Data → Remove Duplicates. Clear “My data has headers” and compare **only column A**.
3. A2 goes blank but B2 still shows 38. Save as XLSX, reopen and recalculate. D1 gives 11 and D2 still gives **67**. Repeat the search on A1:B2 and it now finds two different site codes: 11 and a blank.

The [command](../../../crates/calc-skin/src/workbook.rs#L2224-L2230) keeps the first record for each chosen key. All three inputs below show the same two records beforehand, and the dialog's query reports one to remove and one to keep. The command succeeds in all three.

| How the two records were entered | A2 afterwards | B2 afterwards | Sum of counts |
|---|---|---|---:|
| Four typed numbers | blank | blank | 29 |
| Counts from B1 as above | blank | 38 | 67 |
| Sites from `=SEQUENCE(2,1,11,0)` in A1, counts typed | 11 | blank | 29 |

In the third case the command erases 38 but leaves both 11s. It finds the duplicate again. Even **A1:A2 alone**, with only that formula in A1, suffices: Remove Duplicates accepts twice, both 11s remain, and the XLSX before and after the first command is byte for byte the same.

If the command cannot remove the complete record without splitting a formula's result, it should refuse before changing either column. This is a consistency check within DNA Calc. I did not check which response Windows Excel gives.

**Workaround for a fixed copy:** copy both columns, use Paste Values in a separate range and remove duplicates there. All 16 trials kept one site and a total of 29, with or without headings, before and after reopening. The copy no longer updates when the inputs change.

## The check protects rows that move, not rows cleared in place

The [dialog](../../../apps/dna-kit/src/dialogs/remove_duplicates.rs#L111-L127) builds the success message from the counts **before** the command. [The host](../../../crates/calc-host/src/duplicates.rs#L103-L131) puts the first occurrences first and repeats last. With the duplicate already last, the order is unchanged. The [row sorter](../../../crates/calc-host/src/actions.rs#L3250-L3255) marks a multirow result as stationary, then [skips the check for a row that stays in place](../../../crates/calc-host/src/actions.rs#L3318-L3335).

Remove Duplicates then [clears the last row](../../../crates/calc-host/src/duplicates.rs#L154-L160). [Clearing A2:B2](../../../crates/calc-doc-model/src/root.rs#L1152-L1161) clears the typed entry. It does not remove the formula in row 1 that still fills the other cell. This needs neither an earlier save nor a change in the size of the result, unlike [shifting cells](shifted-bird-count.md).

Add a third site, 13, and make B1 fill three counts, 29, 38 and 47. Moving the third row up now triggers the refusal for moving a multirow array. The file stays unchanged. With typed counts the command keeps the correct pairs (11, 29) and (13, 47). With sites 11, 13, 11 and only the first two counts supplied by the formula, removing the last row also works.

## Run the case

```sh
bash docs/reviews/codex/cases/entry.sh duplicate_bird_counts target/duplicate-review
```

The [case](cases/entry.rs#L3525-L3577) checks the preview, both sums, reopening, Undo and Redo. It accepts a refusal that leaves both sums alone for a spill. It failed the final comparison on clean isolated Linux x86-64 builds of master `34206e4b0f6b59326a2f139ffe7f6ccd13b6b645` and `e29244f4d2b8e80f665d24d0abeab3b2ffcbd3b3`. I used Classic's workbook commands without a browser or live Excel.

I checked 180 previews over two, three and five rows, comparing the first column, second column or both, with and without an extra label and with and without reopening first. All 60 commands with duplicates succeeded. All 24 with typed inputs or separate formulas left one record. The other 36 left **84 incomplete records** in total. Undo restored the rows. Redo, rebuilding and reopening repeated each result. I independently checked 504 values including 240 totals and counts, and the 36 spilled ranges in the 60 files.
