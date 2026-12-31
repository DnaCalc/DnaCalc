# Two payments of 149 and 150 print as 599 paid and only 1 still due

**High for reconciling payments.** The second payment becomes a formula that keeps the order marked paid even when its quantity changes. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. In an empty folder put the released CLI on PATH. Copy [invoice.xlsx](cases/receipts27/invoice.xlsx) to two.xlsx. Run `dnacalc tui two.xlsx` at 126×26. Two orders for two and six units at 75 owe 150 and 450. Paid is blank.
2. Press Right and Down to B2. Copy the first charge with Ctrl+C. Press Right to C2.
3. From a separate plain text source use the **terminal's paste command** to paste `149`. Press Down. From the plain text source paste `150` at C3. These are two separate text pastes. Do not press the worksheet's Ctrl+V. Press Escape, Ctrl+S, wait for Saved and press Ctrl+Q.
4. Run `dnacalc text two.xlsx`, `dnacalc diff two.xlsx` and `dnacalc print two.xlsx --out two.pdf`. Repeat from fresh copies with Escape just after pasting 149, or with both payments pasted together on separate lines at C2.
5. To repeat without a desktop clipboard, run `python3 payments.py` with [payments.py](cases/receipts27/payments.py), pexpect and invoice.xlsx. It checks the grid sent 150 to the terminal, then sends two independent bracketed text pastes. It also tests Undo and Redo.

| Terminal entry | Paid in C3 | Total paid | Balance due |
|---|---|---:|---:|
| [Separate pastes](cases/receipts27/two.xlsx) | `=$A3*75` giving 450 | **599** | **1** |
| [Escape after 149](cases/receipts27/clear.xlsx) | 150 | 299 | 301 |
| Both lines together | 150 | 299 | 301 |
| Separate pastes without the earlier Ctrl+C | 150 | 299 | 301 |

**Observed** — The first paste records 149. The second matches the old displayed charge, and the grid pastes a shifted copy of B2's formula. All eight formulas pass diff. Undo removes the second payment. Redo restores the wrong 450. Run `dnacalc set two.xlsx A3 7 --out seven.xlsx` and `dnacalc get seven.xlsx C3 D4`. Paid increases to 525 and the balance stays at 1. Starting from clear.xlsx instead leaves Paid at 150 and the balance rises to 376.

**Expected** — The terminal description in §2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, says terminal paste brings in text. A new receipt should stay at the amount received. The terminal uses a match with its earlier clipboard text to recognize a workbook copy. Even a different intervening text paste leaves that copy active. The guide should tell readers to press Escape to clear a previous copy before pasting figures from another program.

**Reproduction** — 2/2 fresh folders with six new terminal sessions each. The PDFs and stored totals agreed. [make.py](cases/receipts27/make.py) generates the starter with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Tests used private terminals without reading a desktop clipboard.

**One-payment check** — In another fresh copy, omit 149 and paste just 150 at C3. This also records 450, even with a trailing newline in the incoming text. Pasting 149 there records 149. If the earlier action on B2 was Cut, pasting 150 moves B2 to C3, leaves B2 empty and gives #REF! in D3 and D4. Escape after Cut keeps B2 intact. [receipts.py](cases/receipts27/receipts.py) repeated all seven variants in 2/2 additional fresh folders.
