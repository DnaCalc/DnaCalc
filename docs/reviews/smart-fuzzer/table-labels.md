# A case-sensitive total loses both sales in a GROUPBY table

Enter these two rows in A1:C2, without the headings.

| A | B | C |
|---|---|---|
| east | Pen | 10 |
| East | Pad | 20 |

The final 1 asks GROUPBY to treat the two fields as a table.

```
=GROUPBY(A1:B2,C1:C2,SUM,0,0,,,1)
```

Both programs put Pad before Pen. Excel labels both rows **East**. DNA Calc labels both **east**. A report that selects the exact region code therefore shows **30 in Excel** and **0 in DNA Calc**.

```
=LET(t,GROUPBY(A1:B2,C1:C2,SUM,0,0,,,1),SUM(IF(EXACT(CHOOSECOLS(t,1),"East"),CHOOSECOLS(t,3),0)))
```

Swapping the capital letters reverses the difference. Putting Pad first in the input restores agreement. Sorting the output by descending product or amount still gives different labels, as do COUNTA and MIN.

Both programs agree with one field and with the default hierarchy. The [earlier table test](../../../crates/calc-host/tests/fixtures/engine/ms-groupedit-table/scenario.json) varies the **last** field. Here the **first** field differs. In `crates/calc-func/src/catalogue/grouping.rs`, `spell_as_first_row` takes the first spelling in input order for a table. In these examples Excel takes the spelling beside Pad even when the output shows Pen first.

[Ten questions](table-labels.txt) gave the same seven differences and three agreements in two fresh workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `9238130ec4`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/table-labels.txt`
