# Ticking either 7 in a filter selects both

The Code filter offers one box for the number 7 and another for the text `7`. Clear all the boxes and tick just one. **Both rows stay visible and both boxes come back ticked.** The subtotal includes 11 birds from one row and 29 from the other, whichever box you chose. Saving and reopening keeps 40.

## Two choices give the same result

1. Enter `Code` and `Birds` in A1:B1. Below them enter the three rows shown here. Leave the number format at General.

   | Row | A | B |
   |---|---|---:|
   | 2 | `7` | 11 |
   | 3 | `="7"` | 29 |
   | 4 | `Pine` | 53 |

2. Put `=SUBTOTAL(109,B2:B4)` in D1. It gives 93. Turn on Filter for A1:B4.
3. Open the Code list, clear Select All, tick the first 7 and apply. Read D1 and open the list again. Undo and repeat with the second 7.

| Entry in A3 | Choices besides Pine | Visible rows | D1 | Checked on return |
|---|---|---|---:|---|
| `="7"` | Two, choose either | 2 and 3 | 40 | Both |
| `=7` | One, choose it | 2 and 3 | 40 | The one choice |
| `="07"` | Two, choose 7 | 2 | 11 | Only 7 |
| `="07"` | Two, choose 07 | 3 | 29 | Only 07 |

The last three results are consistent. The first loses the selection. If the filter treats both codes as one, the list can offer a single box, as it does for two numbers. If it offers two independent boxes, applying one should keep just that choice. This check needs no assumption about which design Windows Excel uses.

## Run the case

From the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh filter_code_ticks target/filter-review
```

The [case](cases/entry.rs#L2200-L2260) reads Classic's [choices](../../../crates/calc-skin/src/query.rs#L664-L669) and sends each offered value through [the workbook command](../../../crates/calc-skin-host/src/batch.rs#L2466-L2473). It checks visible rows against the calculated subtotal, Undo, Redo and XLSX reopen with rebuild. On clean isolated `09dd44037256fe909ad8e7305f6131a146c5e8dd`, Linux x86-64, Automatic, only the final comparison fails: checked indices `[0, 1]` after choosing `[0]`. Choosing `[1]` also gave `[0, 1]`.

I repeated 144 selections with the grid's list and submission code compiled natively. Before applying, exactly one box was ticked in every trial. In 80 trials both returned ticked. These included a number formatted as `07` beside text `07`, TRUE and `#N/A` beside their text spellings, and a number formatted as `K07` beside text `k07`. All 48 distinct choices and 16 single-box controls worked. I reversed the codes, used ranges and tables, and filtered before and after reopening. No browser or live Excel run.

In all 32 pairs with identical labels, choosing opposite boxes produced identical unpacked XLSX files. In the eight pairs with `K07` and `k07`, only the part holding the filter differed. Both kept the same rows and subtotal.

## The command loses the distinction

The host [groups choices by type and lowercase text](../../../crates/calc-host/src/filter.rs#L1496-L1548). The grid [gives each box an index](../../../apps/dna-grid/src/filter_list.rs#L298-L299) and [changes its tick separately](../../../apps/dna-grid/src/filter_list.rs#L311-L325). But [Apply](../../../apps/dna-grid/src/filter_menu.rs#L217-L230) sends only the selected [strings](../../../crates/calc-skin/src/workbook.rs#L2245-L2251). Either 7 sends the same list, `["7"]`.

The filter [lowercases the selected strings](../../../crates/calc-host/src/filter.rs#L1026-L1034) and [matches each row](../../../crates/calc-host/src/filter.rs#L1254-L1264) by its [formatted text](../../../crates/calc-host/src/filter.rs#L301-L317). That also explains `K07` and `k07`. The subtotal counts the visible rows correctly. The [custom condition with tildes](filter-tilde.md) uses a different comparison. I found no matching report in the review or tracker under dc-2y7n7.
