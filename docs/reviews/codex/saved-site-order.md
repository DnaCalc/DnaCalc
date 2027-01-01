# Reapply reverses a custom sort after reopening

**Rejected on January 1.** [Windows Excel 16.0.20729](../codex-answers.md#saved-site-ordermd) also reads `Wood, East` and `Hill` back as three entries, even when the original custom list is still available. DNA Calc again matches Excel on `c41695146`. The original test below still flags the change of order. That expectation was wrong for a comma. The [site code case](saved-site-code.md) uses no comma inside an entry and remains separate.

**A comma in a site name changes which sighting comes first.** DNA Calc puts `Wood, East` above `Hill` as requested and reopens the file in that order. Choose Reapply without editing a cell and Hill comes first. A formula reading the first count changes from 29 to 11. Saving again keeps 11.

## Two sightings are enough

1. Enter `Site` and `Birds` in A1:B1. Enter `Hill` and `11` in row 2, `Wood, East` and `29` in row 3. Put `=B2+0` in D1.
2. Make A1:B3 a table with headers, or turn on Filter for that range. Add a custom list with `Wood, East` on the first line and `Hill` on the second. Sort by Site using that list. D1 gives 29.
3. Save as XLSX and reopen. Select A1 and choose Data > Reapply. Compare with Reapply before closing the workbook.

| First list entry and matching site | Reapply before closing | Reapply after reopening |
|---|---|---|
| `Wood East` | `Wood East` (29) | `Wood East` (29) |
| `Wood, East` | `Wood, East` (29) | **Hill (11)** |

Both the table and the range gave these results. [The project's regression test](../../../crates/calc-host/tests/rules_edits.rs#L517-L558) checks that three simple entries retain their order. I had assumed the same applied to entries containing commas. Choosing the original list again in Sort restores the intended order.

## Two different lists produce identical files

For a separate check, start with Pond and Hill. Sort once with two entries, `Wood,East` and `Hill`. Start over and sort with three entries, `Wood`, `East` and `Hill`. Both put Hill before Pond. **The two XLSX files were byte for byte identical** for the table, and again for the range. Both wrote `customList="Wood,East,Hill"`.

Replace Pond with `Wood,East` and reapply. Without closing, the two-entry list puts the new site first and the three-entry list leaves Hill first. After opening the files, both leave Hill first. This check used Save and Open without requesting a rebuild.

[Custom Lists](../../../apps/dna-kit/src/dialogs/custom_lists.rs#L165-L183) takes one entry per line. [Sort](../../../apps/dna-kit/src/sort_dialog.rs#L87-L93) passes those strings separately. The [XLSX writer](../../../crates/calc-doc/src/save/filter.rs#L277-L289) joins them with commas. The [reader](../../../crates/calc-doc/src/load/filter.rs#L132-L138) splits at every comma and trims spaces. [Reapply](../../../crates/calc-host/src/actions.rs#L2906-L2917) now sees `Wood` and `East` separately. The original site is absent, so it [sorts after the listed sites](../../../crates/calc-host/src/actions.rs#L3528-L3540). The [table writer](../../../crates/calc-doc/src/save/tables.rs#L68-L81) and [worksheet filter writer](../../../crates/calc-doc/src/save/filter.rs#L244-L251) use the same code.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh saved_site_order target/site-order-review
```

The [case](cases/entry.rs#L2328-L2376) runs Classic's [Sort](../../../crates/calc-skin-host/src/batch.rs#L3200-L3227) and [Reapply](../../../crates/calc-skin-host/src/batch.rs#L2442-L2457) through the workbook port. It reads both site names and the calculated D1, including after saving again and rebuilding. The final assertion fails for the two reopened comma cases. The other six agree. Clean isolated master `95af0946d6cd38b942712fd7f4b0cf29349aa7aa`, Linux x86-64, Automatic. No browser or live Excel run. This shows DNA Calc losing a distinction it accepted. It does not establish how Excel saves such a list.

With six sightings and a second sort key, all 64 reopened comma cases changed order. All 192 controls agreed. These included edits that changed ties, both directions for the second key and three column insert positions. I checked the saved references, row contents and first ID against the XML in 384 files. In a further 64 trials, Clear removed the saved order in all 32 attempts. With a filter hiding a third site and no Clear, the first count still changed to 11 in six reopened comma cases, even though the visible subtotal stayed 40.
