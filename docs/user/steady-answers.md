# Where Excel's answer can change and DNA Calc's stays the same

In a few rare cases Excel doesn't always give the same answer to the same formula. The answer depends on what Excel calculated before, on
which kind of calculation came last, or on chance. No workbook can rely on such an answer, so DNA Calc doesn't copy it. It gives one steady
answer, or refuses the formula and says so.

This page lists the kinds of case we know, each with an example that you can try. Where nothing else is said, we saw them in Excel for Windows,
version 2612, build 16.0.20729.20116. Other versions may behave differently. Formulas that crash or hang Excel are not on this page.

| Case | Excel | DNA Calc |
|---|---|---|
| [WEEKNUM with an unknown type](#weeknum-with-an-unknown-type) | Goes by what it calculated before | Goes by the same formula only, or refuses |
| [INDIRECT with a single dot](#indirect-with-a-single-dot) | Works as the file opens, fails later | Always `#REF!` |
| [A macro sorts a table without its header](#a-macro-sorts-a-table-without-its-header) | Sorts the header in among the rows | The header stays |
| [Two arrays want the same cell](#two-arrays-want-the-same-cell) | Either can win | The first in row order wins |
| [A what-if table frees a blocked array](#a-what-if-table-frees-a-blocked-array) | The array shows a value from the trial | `#SPILL!` |
| [A what-if table that reads another one](#a-what-if-table-that-reads-another-one) | Which change you made first decides | The order of the changes doesn't matter |
| [AGGREGATE and MATCH in an array formula](#aggregate-and-match-in-an-array-formula) | Goes by the kind of calculation that came last | Always as a full calculation |
| [An array calculated in row order](#an-array-calculated-in-row-order) | Shows other values until it is calculated again | Always the usual values |
| [Values that change in the file](#values-that-change-in-the-file) | Shows the changed value after opening | Calculates as it opens |
| [GROUPBY with a filter, run several times](#groupby-with-a-filter-run-several-times) | The first run changes the filter for the next | The same filter each time |
| [AMORDEGRC for part of a period](#amordegrc-for-part-of-a-period) | Gives a number left over from before | Refuses |

## WEEKNUM with an unknown type

The second argument of WEEKNUM says on which day a week starts. Excel lists 1, 2, 11 to 17 and 21. Type 1 in B1 and enter this:

```
=0*WEEKNUM(44928,2)+0*WORKDAY(44928,B1)+WEEKNUM(44928,99)
```

- **Excel:** `#NUM!`. With 0 in B1 it gives 2. For the unknown type 99, Excel takes the week start that the WEEKNUM before it used, in this
  formula or in another cell. Some functions in between, such as WORKDAY, make it forget, and then the answer is `#NUM!`.
- **DNA Calc:** 2, with 1 and with 0 in B1. It goes by the WEEKNUM before it in the same formula. If other formulas in the workbook use WEEKNUM
  too, it refuses the one with the unknown type.

Give WEEKNUM a type from the list, and both programs agree.

## INDIRECT with a single dot

Type 1 in A1 and 2 in A2. Enter this in D1, save the workbook and open it again:

```
=SUM(INDIRECT("A1.A2"))
```

- **Excel:** 3 while it opens the workbook, and `#REF!` from the next calculation on. Three or more dots do the same.
- **DNA Calc:** always `#REF!`.

Write `A1:A2`. Two dots, `A1..A2`, work in both programs too.

## A macro sorts a table without its header

Make a table of A1:B4, with the headers ID and Cost and the rows a 3, b 1 and c 2. This macro sorts its rows and says that they have no header:

```vba
Range("A2:B4").Sort Key1:=Range("B2"), Order1:=xlAscending, Header:=xlNo
```

- **Excel:** sorts the header in among the rows, although it isn't part of the range. The table then has the headers b and 1, and ID and Cost are
  its last row. Formulas that name the column change with it: `=SUM(Sales[Cost])` becomes `=SUM(Sales[1])`.
- **DNA Calc:** sorts the three rows and leaves the header in place.

Excel does this every time. We don't copy it because it damages the table. Sort the whole table with `Header:=xlYes`, and both programs agree.

## Two arrays want the same cell

Type 1 in D1, and enter these two formulas. Then change D1 to 2, so that both arrays grow into B2:

```
B1:  =SEQUENCE(D1)
A2:  =SEQUENCE(1,D1,10)
```

- **Excel:** one of them gets the cell and the other shows `#SPILL!`. When we tried it, A2 won. Neither the place nor the direction decides: the
  same change can end one way the first time and the other way the second.
- **DNA Calc:** the formula that comes first wins, going row by row from the top and from left to right. Here that is B1. An array that has the
  cell already keeps it, as in Excel.

## A what-if table frees a blocked array

Type 9 in B2 and `=SEQUENCE(2)` in B1, so that the 9 is in the array's way and B1 shows `#SPILL!`. Make a what-if data table with B2 as its
column input cell, and leave its first value blank. With the blank, the array has room during that trial.

- **Excel:** afterwards B1 shows 1, the value from the trial, and no `#SPILL!`, although the 9 is back in B2.
- **DNA Calc:** B1 shows `#SPILL!`, because the 9 is in the way.

If Excel saved the workbook, its file says that the 9 is a result of the array. DNA Calc calculates the array when it opens that file, so B2 then
shows 2. Type the 9 again to get it back.

## A what-if table that reads another one

Type 7 in A1, 11 in A2, 17 in A3, 5 in C2 and 11 in F2. Give 19 the name `Birds`. Enter `=A1+A3` in D1, `=D2+A2` in G1 and `=A2+Birds` in H1. Make
a what-if data table of C1:D2 with A1 as its column input cell, and one of F1:H2 with A2 as its column input cell. The second table now reads D2, a
result of the first. Switch to manual calculation. Change A3 to 29, then change `Birds` to 47, and press F9 once.

- **Excel:** H2 shows the new 58, but G2 still shows 33, worked out with the old D2. The next F9 gives 45. Change `Birds` first and A3 second, and
  G2 shows 45 at once.
- **DNA Calc:** H2 shows 58 and G2 shows 45 at once, in either order.

If A3 is the only change, G2 can be one calculation behind in both programs. Press F9 again to bring it up to date.

## AGGREGATE and MATCH in an array formula

Type 2, 5 and 8 in A1:A3, and 1 and 2 in B2:B3. Select D2:D4 and enter this with **Ctrl+Shift+Enter**:

```
=AGGREGATE(14,6,A1:A3,B2:B3)
```

| | D2 | D3 | D4 |
|---|---|---|---|
| Excel, after you type 2 in B3 again | 8 | 5 | `#VALUE!` |
| Excel, after a full calculation (**Ctrl+Alt+F9**) | 8 | 8 | 8 |
| DNA Calc, always | 8 | 8 | 8 |

In an ordinary calculation Excel gives each cell the number from its own row, and in a full one it gives the first number to all. MATCH does the
same when its match type comes from several cells. To get the largest, the second largest and so on, enter a formula for each cell.

## An array calculated in row order

Type 1, 2 and 4 in B2:B4. Select F2:F4 and enter this with **Ctrl+Shift+Enter**:

```
=SUM(INDEX(B2:B4,{1;2;3}))
```

Both programs show 1, 2 and 4. Now run this macro:

```vba
Range("F2:F4").CalculateRowMajorOrder
```

- **Excel:** shows 7 in all three cells until the formula is calculated in the ordinary way again, for example with `Range("F2:F4").Calculate`.
- **DNA Calc:** keeps 1, 2 and 4.

## Values that change in the file

Excel can't keep every value in a file. It saves a number closer to zero than about 2.2E-308 as 0, and the error `#GETTING_DATA` as `#N/A`. To see
it, enter these, save the workbook and open it again:

```
B1:  =1.5*2^-1022-2^-1022
C1:  =B1*2^1022
```

- **Excel:** C1 shows 0.5, but B1 is now 0. A new formula such as `=B1*2^1022` gives 0. That lasts until something calculates B1 again, for example
  **Ctrl+Alt+F9**.
- **DNA Calc:** calculates the workbook as it opens, so B1 has its right value at once.

## GROUPBY with a filter, run several times

GROUPBY takes one number that says whether there are headers. Given two, it runs twice and shows the first cell of each result. Type North, South,
North in B1:B3, Book, Pen, Pad in C1:C3, `=SQRT(-1)`, 125 and -1 in D1:D3. The filter is in E1:E3: type 1 in E1, leave E2 empty and enter
`=SQRT(-1)` in E3.

```
=GROUPBY(B1:C3,D1:D3,COUNT,{2;0},-1,-1,E1:E3)
```

- **Excel:** `#VALUE!` and then Total. An error in the filter makes the first run fail, as it should, but the second run no longer sees it.
- **DNA Calc:** `#VALUE!` twice.

## AMORDEGRC for part of a period

```
=AMORDEGRC(2400,39679,39813,300,1E-100,0.15,1)
```

- **Excel:** for a period below 1 it gives a number left over from a calculation before it. The same formula gave 0, 485 and 776 in one
  session. We saw this in the builds 16.0.20527 and 16.0.20625.
- **DNA Calc:** refuses the formula.

Use whole periods, from 0 on, and both programs agree.

## The evidence

The first eight cases come from test workbooks that we ran in Excel step by step. Each has its steps and Excel's answers, and
[this list](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-host/tests/fixtures/engine/known-differences.tsv) names them by kind. If Excel gives you another answer than this page says, or you know a case that is missing, please [tell us](README.md).
For everything else that differs, see [Where DNA Calc differs from Excel](compatibility.md).
