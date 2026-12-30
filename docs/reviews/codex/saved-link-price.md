# Two saves of the same linked order give 0 and 34

**Open · 2026-12-30 · DNA Calc**

Move a price to another existing sheet. The linked order in a second workbook gets the **right formula**, but the first save leaves out the price of 17. Open that file without the source and recalculate: **the order costs 0 instead of 34**. Saving again gives 34 in this example. With an unrelated [fixed array](#a-fixed-array-keeps-the-price-out-of-both-copies), even the second copy can lack the price.

## Keep both saves

1. In sales.xlsx put 17 in Sheet1!A1 and `=A1*2` in B1. Add a blank worksheet called Rates **before** making the link.
2. Open summary.xlsx in another window of the same application. Enter `=[sales.xlsx]Sheet1!A1*2` in A1. Both orders show 34.
3. In sales.xlsx cut Sheet1!A1 and paste it at Rates!D3. The local order still shows 34. The summary formula now reads `=[sales.xlsx]Rates!D3*2`.
4. Save the summary twice without any edits. Keep each file separately. Close both workbooks. Open each summary on its own without updating links and rebuild its calculation.

| Other link in summary before Cut | First save | Second save |
|---|---:|---:|
| B1 reads `=[sales.xlsx]Rates!J5` | 34 | 34 |
| None | **0** | 34 |

**Expected: 34 throughout.** Neither the price nor its quantity changed. The unrelated link to empty J5 is not part of the order. The [host contract for links](../../../crates/calc-host/src/linked_books.rs#L1-L4) keeps the last values when the other workbook is closed. The [existing move test](../../../crates/calc-host-vba/tests/fixtures/between-books/questions.bas#L311-L334) already has links to both sheets.

## The first file omits D3

In the failing case the live summary reports `MissingInput` before Save. That refusal is not a zero. The worksheet XML has the new formula and no result. In `xl/externalLinks/externalLink1.xml` the file lists Rates but has empty sheet data for it. The working file includes D3 with 17. The reopened zero comes from a fresh calculation. The [other move defect](moved-price.md) keeps the old address even after rebuilding. Here the address is correct in both saves.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh saved_link_price target/review-moved-price
```

The [setup](cases/entry.rs#L541-L568) and [case](cases/entry.rs#L599-L630) start fresh for each pair of saves, close the two windows, check the formula in both files and compare calculated results by bits. The ordinary Save assertion failed on a clean build of isolated master `92633d1ef123ff393781b1058b2d2b894e7694bd`, Linux x86-64, Rust 1.94.1, default settings, automatic calculation, no random inputs. No Excel run.

Of 128 additional files, **16 reopened at zero**: eight ordinary saves and eight Save Copy As. All 16 lacked the price. The other 112 held 17 and recalculated to 34. I checked the external link XML in each. The failures followed a move to the other sheet or Redo of that move, with no other link to Rates. Rebuilding before the first save alone did not help. A second save or an unrelated source edit did. Same-sheet moves, Undo without an intervening save, and a second link to Rates worked. Both a literal price and `=9+8` reproduced the loss.

**Hypothesis:** after [rewriting the reference](../../../crates/calc-host/src/linked_books.rs#L455-L467), the [value reader](../../../crates/calc-host/src/linked_books.rs#L145-L168) can skip the previously unread sheet. [Save](../../../crates/calc-host/src/session.rs#L1832-L1839) then [keeps only the cells read and requests another refresh](../../../crates/calc-host/src/linked_books.rs#L511-L529). I found no matching report in either tracker or review. dc-ylr covers reading existing external values, not losing an input on the first save.

## The first recovery copy loses the price too

The same command also tests the [copy the desktop keeps for recovery](../../../apps/dna-calc-desktop/src/app/windows.rs#L141-L143). On clean isolated master `8329dced3bab40bb999957d547e3484aab89471e` both Save and [copy_for_recovery](../../../crates/calc-skin-host/src/own_windows.rs#L173-L181) gave 0 then 34, or 34 twice with the extra link. This checks the file the host supplies, without simulating a crash or running Restore. The [existing recovery test](../../../crates/calc-skin-host/tests/macro_feed.rs#L2418-L2485) passed. It checks the live link after taking a copy, without reopening that copy.

In 128 more pairs of files, one ordinary save and one recovery copy from separate sessions, **12 pairs omitted D3** and recalculated to zero. The other 116 pairs kept the right input and total. I checked the saved external values and rebuilt every copy alone. Direct references, workbook names and sheet names all showed the loss. Saving once before the move did not prevent it. Every second copy after the move worked.

## A fixed array keeps the price out of both copies

Repeat steps 1–3. In the summary enter `={1;2}` as a single fixed array over D1:D2. In sales.xlsx change Rates!D3 from 17 to 73. The local order now costs **146**. Rebuild the summary, save it twice and reopen each copy alone as in step 4.

| D1:D2 in the summary | Link to Rates!J5 before Cut | First save | Second save |
|---|---|---:|---:|
| `=SEQUENCE(2)` in D1 | No | 146 | 146 |
| Fixed array | Yes | 146 | 146 |
| Fixed array | No | `MissingInput` | `MissingInput` |

All six files calculate 1 and 2 in D1:D2. None of the orders reads either cell. Each has the right formula, `=[sales.xlsx]Rates!D3*2`. The last two files cannot calculate it because D3 is missing. This is a refusal, distinct from the zero above.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh array_link_price target/review-moved-price
```

The [case](cases/entry.rs#L1670-L1720) failed on clean isolated master `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`, Linux x86-64, Rust 1.94.1, automatic calculation, default settings. No random inputs or Excel run. The original case still gave 0 then 34.

In 360 further trials I checked both XLSX copies against the source price and read the external link XML. **36 pairs omitted the price twice**, half ordinary saves and half recovery copies. Twelve followed a move, twelve a [name change](named-price.md#redirecting-a-working-name-loses-the-new-price) and twelve the same change through another name. All 36 had a two-cell fixed array, half on another tab. In 24 more pairs just the first copy lost the price and gave zero. Both copies agreed with the source in the remaining 300 pairs.

**Hypothesis:** [formula_cells](../../../crates/calc-host/src/state.rs#L1885-L1902) includes both cells of a fixed array. In the two-cell trials [precedents](../../../crates/calc-host/src/state.rs#L1712-L1722) returned `None` for D2 even after rebuilding. That makes [read_areas](../../../crates/calc-host/src/linked_books.rs#L145-L155) return `None` for the whole workbook. [Following a price change](../../../crates/calc-host/src/linked_books.rs#L455-L467) then uses an empty list of cells to read, and [Save](../../../crates/calc-host/src/linked_books.rs#L511-L529) returns from `trim_links` before requesting another refresh. A one-cell fixed array and the spill had no such missing list.
