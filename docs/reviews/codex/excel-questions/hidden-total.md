# Does a hidden Total Row follow a moved input?

**Answered and repaired · 2027-01-01.** [Excel for Windows follows the input](../../findings.tsv#L251). With the [repair](https://github.com/DnaCalc/DnaCalc/commit/10a924901537fce8fc1e642bd7615022b340f7ee), DNA Calc restored 107 in all 32 trials, including after reopening. Turning on totals now moves the comparison formula from A6 to A7. The original question and measurements follow.

1. In a blank worksheet put `Count` in A1, 7 in A2 and 100 in D1. Make A1:A2 a table with headers. Name it `Birds`.
2. In A6 enter `=SUM(Birds[Count])+$D$1`. Turn on **Table Design > Total Row** and type the same formula in A3. Both give 107.
3. Turn off Total Row. Cut D1 and paste it into E1. Put 3 in D1. Turn Total Row back on.

**Question for Excel for Windows:** What formulas and values appear in A3 and A6? Repeat from the start, replacing Cut and Paste with inserting a cell at D1 and shifting right, then with inserting the entire column D. In each case put 3 in the newly empty D1.

**Prediction:** if the hidden total follows the input as the visible formula does, both cells will read E1 and show 107. If Excel remembers the original formula text, A3 will read D1 and show 10. Microsoft says [Excel remembers formulas when the row is turned off](https://support.microsoft.com/en-us/excel/get-started/total-the-data-in-an-excel-table), without saying what happens if an input moves in between.

| DNA Calc Classic on `416aede20` | Restored total in A3 | Ordinary formula in A6 |
|---|---|---|
| Cut and paste D1 to E1 | 10 from D1 | 107 from E1 |
| Insert a cell at D1, shift right | 10 from D1 | 107 from E1 |
| Insert column D | 107 from E1 | 107 from E1 |

The same totals came back without A6, after Undo and Redo of the move, and after saving and reopening while the row was off. In the saved table, `totalsRowFormula` already referred to D1 after the cut. [Cut](../../../../crates/calc-host/src/copy.rs#L1627-L1691) and [shifting cells](../../../../crates/calc-host/src/shift.rs#L291-L354) update worksheet formulas. [Whole-column edits](../../../../crates/calc-doc-model/src/structural.rs#L430-L448) also update the stored formula that [restores the total](../../../../crates/calc-host/src/tables.rs#L902-L905).

A related case with a calculated column gave 107 for the existing row and 16 for a new count of 13 after the cut. Microsoft [lists moving a referenced cell as a calculated-column exception](https://support.microsoft.com/en-us/office/inconsistent-calculated-column-formula-5d2735ec-a8f2-4a06-a5f7-8b4352a4fa8d). The one-column example above has no calculated column. No defect counted.
