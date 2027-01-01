# Reapply no longer recognizes a site code after reopening

**Reapply puts Hill first even though the saved custom order puts `Plot_x2025_North` first.** The site code still looks right in the cell. With no edits, the count for the first site changes from 29 to 11 and stays 11 on the next save. Choosing the original list again in Sort restores 29.

## Two sightings are enough

1. Enter `Site` and `Birds` in A1:B1. Enter `Hill` and `11` in row 2, `Plot_x2025_North` and `29` in row 3. Put `=B2+0` in D1.
2. Make A1:B3 a table with headers, or turn on Filter for that range. Sort by Site with a [custom list](../../../apps/dna-kit/src/dialogs/custom_lists.rs#L165-L183) containing `Plot_x2025_North` on the first line and `Hill` on the second. D1 gives 29.
3. Save as XLSX and reopen. D1 still gives 29. Select A1 and choose Data > Reapply. Compare with Reapply before closing, then repeat with a capital X in both the cell and the list.

| First list entry and matching site | Reapply before closing | Reapply after reopening |
|---|---|---|
| `Plot_X2025_North` | 29 | 29 |
| `Plot_x2025_North` | 29 | **11** |

Both the table and the filtered range gave these results. The [existing Reapply test](../../../crates/calc-host/tests/rules_edits.rs#L513-L558) expects both to use the last custom order on reopening. Here even the original two distinct names are unchanged.

## Only the list keeps the file spelling

The first XLSX stores `Plot_x005F_x2025_North` in the shared strings and `customList="Plot_x005F_x2025_North,Hill"` in the sort condition. The [writer](../../../crates/calc-doc/src/save/text.rs#L25-L43) protects the literal underscore with `_x005F_` because `_x2025_` itself looks like an encoded character. The [table](../../../crates/calc-doc/src/save/tables.rs#L68-L82) and [worksheet filter](../../../crates/calc-doc/src/save/filter.rs#L244-L252) use the [same writer for the list](../../../crates/calc-doc/src/save/filter.rs#L287-L291).

On opening, [the cell reader](../../../crates/calc-doc/src/load/strings.rs#L10-L44) restores `Plot_x2025_North`. The [sort reader](../../../crates/calc-doc/src/load/filter.rs#L132-L138) splits and trims the list without [decoding the text](../../../crates/calc-doc/src/load/filter.rs#L31-L40). The first entry in the reopened workbook's sort key was literally `Plot_x005F_x2025_North`. [Reapply](../../../crates/calc-host/src/actions.rs#L2893-L2926) uses that list. Only Hill matches, so it [comes before the unlisted site](../../../crates/calc-host/src/actions.rs#L3545-L3563).

This differs from the repaired [comma case](saved-site-order.md). The file holds both entries unambiguously. With a comma inside an entry, DNA Calc now [omits the sort](../../../crates/calc-doc-model/src/filter.rs#L138-L145) and Reapply leaves the rows alone. The site code problem also occurred on `33be52944`, before that repair.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh saved_site_code target/site-code-review
```

The [case](cases/entry.rs#L2956-L2959) uses [Classic's workbook port](cases/entry.rs#L2328-L2376) to check both names and the calculated D1 before and after Reapply, then saves and opens again with a rebuild. The final assertion fails for the two reopened lowercase cases. The other six agree. Clean isolated master `84d61c75d0b065f43c723d60a860bc4ad854c369`, Linux x86-64, Automatic. No browser or live Excel run. This checks DNA Calc against its own saved sort.

In 256 three-sighting trials, **48 gave the wrong first row**, 16 each with `_x2025_`, `_xAbCd_` or an internal tab. All needed reopening before Reapply. The other 208 agreed, including the 16 reopened comma lists with no saved sort. Varied an earlier saved order, a second key and an edit to a tied row. Undo and Redo repeated each changed order. Checked the labels, counts, sort keys and two formulas in 640 XLSX files per build. All 128 pairs started with identical unpacked files on each build. The earlier build also failed the 16 comma trials.

In 16 more trials without requesting a rebuild, supplying the original list before Reapply kept 29 in all eight attempts. Without that step, six changed to 11 and the two capital-X controls stayed at 29. Sorting with the original list restored all six, and another Reapply in the same session kept 29.
