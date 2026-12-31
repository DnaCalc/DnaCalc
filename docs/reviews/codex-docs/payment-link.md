# A clean comparison misses “Pay North” switching to South’s receipt cell

**High for reviewing payment templates.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Instructions linked from `docs/user/agents.md` in `deploy/agent-skill/dnacalc/SKILL.md` at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. In a fresh folder put the released CLI on PATH. Start Bash with [old.xlsx](cases/desk47/old.xlsx) and [book.xlsx](cases/desk47/book.xlsx). Each sheet has two unpaid invoices for 750 and a link labelled Pay North in A6. Both links stay inside the workbook.
2. Follow “Workbook files” and “Workbooks in Git”. Run `dnacalc text book.xlsx`, then `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and `echo $?`. Compare the lines from both text commands with `--json` too.
3. Repeat with [removed.xlsx](cases/desk47/removed.xlsx) and [renamed.xlsx](cases/desk47/renamed.xlsx) in place of book.xlsx. The first removes the link but keeps the words. The second changes the label to Pay South.
4. Install the 0.3.1 wheel following the Python guide. Run `python3 receipt.py` with [receipt.py](cases/desk47/receipt.py) beside the four files. It reads the first hyperlink on A6, prints its SubAddress and the cell selected by Follow, then records 750 in the selected cell in a new copy.
5. Run `dnacalc get book-paid.xlsx C2 D2 C3 D3 D4`, `dnacalc diff book-paid.xlsx` and `dnacalc print book-paid.xlsx --out book-paid.pdf`. Compare with old-paid.xlsx.

| Link labelled Pay North | Receipt entered in | North due | South due | Total due |
|---|---|---:|---:|---:|
| [Original](cases/desk47/old-paid.xlsx) | C2 | 0 | 750 | 750 |
| [Revised](cases/desk47/book-paid.xlsx) | C3 | **750** | **0** | 750 |

**Observed** — The comparison prints nothing and exits 0 for both the changed destination and the removed link. The JSON lines agree too. Changing the label does show up and exits 1. In the first pair, the only difference inside the two XLSX files is one digit in A6’s hyperlink destination in `xl/worksheets/sheet1.xml`. All three calculations match in each paid copy.

**Expected** — The listing is described as showing “everything a file holds, one line a cell”. A reviewer needs to see a change in where an instruction sends the user. The library correctly follows each stored destination. The guide should warn that comparing the listings checks the label alone. Check the link count and SubAddress separately before using the template. The overall balance cannot distinguish the two payments.

**Reproduction** — 2/2 fresh folders and local installs. [desk.py](cases/desk47/desk.py) makes the templates with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Verified the changed digit, six printed receipts and 18 matching formula checks. No Git settings changed.

## Two templates that look the same diverge after inserting one row

1. In the same setup run [insert.py](cases/desk47/insert.py) beside removed.xlsx. Both new templates have a name SouthReceipt for C3. One Pay South link uses [C3 directly](cases/desk47/cell.xlsx), and one uses [SouthReceipt](cases/desk47/named.xlsx).
2. Compare `diff <(dnacalc text cell.xlsx) <(dnacalc text named.xlsx)`. The script inserts row 2 in each, saves and reopens. Compare `diff <(dnacalc text cell-insert.xlsx) <(dnacalc text named-insert.xlsx)`.
3. Check the receipt recorded by following Pay South in A7 in each revised file.

Both comparisons exit 0. The name moves to C4 in both. The direct link stays at C3, now North. [North receives 750](cases/desk47/cell-paid.xlsx). The named link goes to C4 and [South receives 750](cases/desk47/named-paid.xlsx). This shows why the distinction matters even when the original destinations agree. Using the name worked for this insertion. I have not checked [Excel's handling of the link](excel-questions.md).

Reproduced in 2/2 independent directories with four matching printouts and 12 matching formula checks.

## A copied February sheet can still post to January

1. In a fresh folder with the wheel run [months.py](cases/desk47/months.py). It makes February twice, first [from scratch](cases/desk47/fresh.xlsx), then [by copying January](cases/desk47/duplicate.xlsx) and changing the month and amount. In both versions Jan and Feb each have their own PaidHere name for B2.
2. Run `diff <(dnacalc text fresh.xlsx) <(dnacalc text duplicate.xlsx)`. Compare the script’s output after reopening each workbook, activating Feb, following Post receipt in Feb!A4 and entering 150.
3. Run `dnacalc print duplicate-paid.xlsx --out duplicate-paid.pdf` and compare with `dnacalc print fresh-paid.xlsx --out fresh-paid.pdf`.

Both listings show the correct names, formulas and amounts. The comparison exits 0. The duplicate still links to Jan!PaidHere. January's balance falls to 150 and February's stays at 750. The fresh link to Feb!PaidHere leaves January at 300 and February at 600. Even checking that the new name exists misses this difference. A link explicitly naming January may intentionally stay there on copy. Check the destination as well as the name.

Reproduced in 2/2 fresh folders, eight printed pages and 16 matching formula checks. [Excel's sheet copy](excel-questions.md) is unchecked.
