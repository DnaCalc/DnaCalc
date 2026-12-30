# A linked order takes the next price entered in the old cell

**Open · 2026-12-30 · DNA Calc**

Cut a price to a new worksheet and use its old cell for another product. The order in the same workbook still costs 34. **The order in another open workbook changes to 58 and saves the wrong formula.** Rebuilding the calculation does not help.

## Move one price, then reuse its old cell

1. In sales.xlsx enter 17 in Sheet1!A1 and `=A1*2` in B1.
2. In another window of the same application, enter `=[sales.xlsx]Sheet1!A1*2` in summary.xlsx, A1. Both orders show 34.
3. Add a sheet called Rates to sales.xlsx. Cut Sheet1!A1 and paste it at Rates!D3. The linked order now shows 0.
4. Enter 29 in the empty Sheet1!A1. Rebuild the calculation in summary.xlsx, save a copy and reopen it.

| When Rates was added | Summary B1 before Cut | Summary A1 after entering 29 | Saved formula in A1 |
|---|---|---:|---|
| Before step 2 | Empty | 34 | `=[sales.xlsx]Rates!D3*2` |
| After step 2 | `=[sales.xlsx]Rates!J5` | 34 | `=[sales.xlsx]Rates!D3*2` |
| After step 2 | Empty | **58** | `=[sales.xlsx]Sheet1!A1*2` |

**Expected: 34 in all three.** A1 does not use B1 or the empty J5. The [Cut contract](../../../crates/calc-host/src/session.rs#L264-L275) makes references follow the moved cells. The [existing test](../../../crates/calc-host-vba/tests/between_books.rs#L72-L78) applies that rule between open workbooks. Its [example](../../../crates/calc-host-vba/tests/fixtures/between-books/questions.bas#L311-L334) has both sheets and links to both before the move. This is a project expectation. No Excel run.

## Reproduce

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh moved_price target/review-moved-price
```

The [case](cases/entry.rs#L537-L597) failed on the last row on a clean build of isolated master `92633d1ef123ff393781b1058b2d2b894e7694bd`, Linux x86-64, Rust 1.94.1, automatic calculation, default settings, no random inputs. It checks calculated amounts by bits before and after rebuilding, then the formula and stored amount on reopening. The saved worksheet XML held `[1]Sheet1!A1*2` and 58. The external link listed only Sheet1 and its A1 value of 29. In a separate run, rebuilding the reopened copy with its saved inputs still gave 58. Changing the actual price to 73 raised the local order to 146 but left the live summary at 58.

Saving immediately after the move, before entering 29, exposed a [separate loss with an existing sheet](saved-link-price.md). The formula moved correctly but its input was absent from the first save.

Of 128 Classic trials with Undo and Redo of the move, 32 gave 58 after refilling the old cell, all with a new tab and no other reference to it. Sixteen used Paste Link and sixteen a typed reference. All 32 saved those results. The other 96 gave 34 at that step and 146 when the price changed. I varied the destination row and column, a literal or formula price, and whether the summary processed the new tab before the move. These checks used native pages and the clipboard bridge, without a browser or OS clipboard.

## Where to look

**Hypothesis:** [link creation](../../../crates/calc-host/src/linked_books.rs#L357-L369) records the sheets then present. [Move translation](../../../crates/calc-host/src/link_positions.rs#L54-L63) filters out a [move with an unknown destination](../../../crates/calc-host/src/link_positions.rs#L172-L185). An unrelated reference to the new sheet gives the summary that missing name. Check names and links in the summary's Undo history too.

Both dc-9420z tests passed. I found no prior report of this case in either tracker or review. The [lost endpoint](undo-linked-total.md) needs deletion and Undo. This one needs neither.
