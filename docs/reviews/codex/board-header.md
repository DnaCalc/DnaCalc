# Moving a Status card changes Previous instead

**Open · 2026-12-29 · DNA Calc**

With two named lists on different worksheets, the Board can take the column labels of the first list and the values of the second. Both lanes look right in this example. Moving Car to Sent overwrites its previous status and leaves its current status at New. Redo and XLSX save and reopen keep the wrong edit.

## Reproduce

Run the [native case](cases/board.rs) from the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/board.sh
```

1. On the first sheet, name A1:C3 `Jobs`. Enter `Item, Status, Previous` as the headings and `A, Open, Open` and `B, Done, Open` as the two rows.
2. Add Sales. Name Sales!A1:C3 `Orders`. Use workbook scope for both names. Enter these cells:

   | Item | Previous | Status |
   |---|---|---|
   | Car | New | New |
   | Van | Sent | Sent |

3. Choose Orders on the Board. The selected lane field is Status. Move Car from New to Sent. Read the two cells for Car in the grid, then Undo, Redo, save and reopen.
4. Repeat in a fresh workbook with just the Sales list one row lower, A2:C4, including the name's reference.

| Sales header | Header order read by Board after Item | Previous, Status after move | After Undo | After Redo and after reopen |
|---|---|---|---|---|
| Row 1 | Status, Previous | Sent, New | New, New | Sent, New |
| Row 2 | Previous, Status | New, Sent | New, New | New, Sent |

The [user guide](../../user/README.md#L63-L72) says that moving a card enters the new status in that row. The [Board design](../../design/front-end/BOARD.md) includes named lists. **Only the cell under Status should change**. The case verifies the actual worksheet headings and selected field before the move. Van is unchanged on reopen. A separate three-card example with distinct Owner and Status values also changed the owner instead of the status.

## Where the labels cross sheets

`apps/dna-view-board/src/sources.rs:80–86` reads all the named lists' headers together. `model.rs:160–168` takes the first cell with a matching row and column, without comparing the worksheet. `reading.rs:139–141` chooses the axis from these labels. `tools.rs:100–128` uses them for the selector. `edits.rs:32–46` writes the chosen column on the correct worksheet. Check the Row panel and the Across and Total selectors too, since they share these column labels.

Verified on an isolated clean build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no random inputs. Reviewed `6408338f9`. The [runner](cases/board.sh) uses the native shell's workbook service, the Board's reader and its move handler. It does not simulate browser events. All seven existing Board unit tests passed. No matching report or engine fixture found. The open suggestion dc-tf5r1 concerns moving cards from formula spills, absent here.
