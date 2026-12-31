# AutoSum gives North the hidden South total when the same two blank cells are selected from below

**High for closing a branch’s tills.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Omarchy README and skinning catalogue at `56909d80981e241045f79a959738f1271cc5b022`. Tested in the terminal.

1. In a fresh folder put the released CLI on PATH beside [split.xlsx](cases/tills40/split.xlsx). Run `dnacalc skin catalogue --json`. Look up grid.select-visible, grid.auto-sum and grid.commit-selection. The two visible North tills have cash and card receipts of 150 + 50 and 65 + 45. The filter hides South’s completed row 3. D5 totals visible rows with SUBTOTAL(109). D6 checks North independently with SUMIF.
2. Copy split.xlsx to reverse-both.xlsx. Run `dnacalc tui reverse-both.xlsx` in a 128×24 terminal. From A1 press Right three times and Down twice to D4. Press Shift+Up to extend the selection to D2, then Alt+; for Visible Cells Only. The two selected totals are empty.
3. Press Alt+= for AutoSum. Note the proposed `=SUM(D3:D3)`. Press Ctrl+Enter to enter it across the selection. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc text reverse-both.xlsx`, `dnacalc diff reverse-both.xlsx` and `dnacalc print reverse-both.xlsx --out north.pdf`. Then change only the hidden closing figure with `dnacalc set reverse-both.xlsx D3 400 --out revised.xlsx`. Run `dnacalc print revised.xlsx --out revised.pdf`.
5. In fresh copies select from D2 with Shift+Down instead. Repeat both directions with plain Enter. Try the same keys on [together.xlsx](cases/tills40/together.xlsx), where both North rows are adjacent. Also try [hidden.xlsx](cases/tills40/hidden.xlsx), with row 3 manually hidden instead of filtered.

| Starting cell in split.xlsx | Confirm with | First till | Second till | North reported |
|---|---|---:|---:|---:|
| D4 | [Ctrl+Enter](cases/tills40/reverse-both.xlsx) | 0 | 260 | **260** |
| D4 | Enter | Blank | 260 | **260** |
| D2 | [Enter](cases/tills40/enter.xlsx) | 200 | Blank | **200** |
| D2 | [Ctrl+Enter](cases/tills40/both.xlsx) | 200 | 110 | **310** |

**Observed** — Starting at D4 makes D2 sum its heading and D4 sum only the hidden D3. Both visible rows have totals and all four formulas pass diff. [Changing South to 400](cases/tills40/reverse-both-revised.xlsx) changes North’s printed report to **400**. North’s check stays 310. Manually hiding the row gives the same problem. With the visible rows together, AutoSum fills both totals correctly in either direction.

**Expected** — The catalogue describes AutoSum entering totals on a selected line of blanks. It explains the search above a single cell. Readers need to know that narrowing the line to visible cells can switch the command to a single draft, even with two blanks still selected. Ctrl+Enter then adjusts that draft for both cells. For this split selection start at D4 and explicitly type `=SUM(B4:C4)` instead of using Alt+=. Ctrl+Enter then gives [both row totals](cases/tills40/explicit.xlsx), unaffected by the change to South. Simply omitting Alt+; leaves an occupied cell in the selection and AutoSum refuses.

**Reproduction** — 2/2 fresh sets, 22 terminal sessions, 28 PDFs and 102 matching formulas. [tills.py](cases/tills40/tills.py) makes the inputs using the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run [total.py](cases/tills40/total.py) and [reverse.py](cases/tills40/reverse.py) with Python 3 and pexpect beside the three inputs. The scripts send Ctrl+Enter as CSI 13;5u. Excel’s treatment of split selections is unchecked.

## Other commands and a hidden column

1. Repeat steps 2 and 3 on fresh copies. In place of Alt+= press `/`, type `Average` or `Count Numbers`, press Enter and then Ctrl+Enter. Repeat from D2 with Shift+Down. From below, Average gives #DIV/0! and 260. Count Numbers gives 0 and 1. From above, the averages are 100 and 55 and both counts are 2.
2. In [months.xlsx](cases/tills40/months.xlsx) select B4 and press Shift+Right, Alt+; and Alt+=. Confirm with Enter. Repeat from D4 using Shift+Left. Then do both with Ctrl+Enter. With a draft column hidden between the months, Enter fills just the starting month, reporting 200 or 110. Ctrl+Enter gives 310 both ways. Here each month has its figures directly above it, so neither direction takes the hidden draft.

These checks reproduced in 2/2 fresh sets. The difference between the layouts matters when choosing which formula to enter across the selection.
