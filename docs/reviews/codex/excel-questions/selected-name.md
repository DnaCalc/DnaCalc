# Does F9 evaluate a name that depends on a LAMBDA parameter?

**Waiting for Excel for Windows · 2027-01-02.** [DNA Calc can substitute an outer name](../selected-name.md). Check the Formula Bar in a blank workbook with no defined names. Record the Excel build and use local separators.

1. In A1 and B1 enter `=LET(birds,29,LAMBDA(birds,LET(nests,birds,nests))(11))`. Record both results. Edit A1, select just the final `nests` and press F9. Record any message, the selected text and the full draft. Cancel and check A1.
2. Repeat separately for the `birds` between the two occurrences of `nests` and for the entire `LET(nests,birds,nests)`. If F9 changes a draft, try Enter in a copy. Record both formulas and results after saving, reopening and recalculating.
3. Try `=LAMBDA(birds,LET(nests,birds,nests))(11)` with no workbook name, then with a workbook name `birds` defined as `=47`. Does the final `nests` behave differently?
4. Repeat with `=LET(birds,29,SUM(MAP({11;13},LAMBDA(birds,LET(nests,birds,nests)))))`. The two calls now use different numbers. Record whether F9 refuses, inserts one value or does something else.
