# Does F9 evaluate a name that depends on a LAMBDA parameter?

**[Excel for Windows 16.0.20729, January 2](../../codex-answers.md#L120-L125):** F9 substituted `#NAME?` for local names, even in `=LET(nests,29,nests)`. DNA Calc deliberately gives a known value or explains why it cannot evaluate a parameter. The [case change](#does-f9-keep-the-local-name-when-its-case-changes) below is still open.

Original questions for the Formula Bar in a blank workbook with no defined names:

1. In A1 and B1 enter `=LET(birds,29,LAMBDA(birds,LET(nests,birds,nests))(11))`. Record both results. Edit A1, select just the final `nests` and press F9. Record any message, the selected text and the full draft. Cancel and check A1.
2. Repeat separately for the `birds` between the two occurrences of `nests` and for the entire `LET(nests,birds,nests)`. If F9 changes a draft, try Enter in a copy. Record both formulas and results after saving, reopening and recalculating.
3. Try `=LAMBDA(birds,LET(nests,birds,nests))(11)` with no workbook name, then with a workbook name `birds` defined as `=47`. Does the final `nests` behave differently?
4. Repeat with `=LET(birds,29,SUM(MAP({11;13},LAMBDA(birds,LET(nests,birds,nests)))))`. The two calls now use different numbers. Record whether F9 refuses, inserts one value or does something else.

## Does F9 keep the local name when its case changes?

Define `été` as `=47` in the workbook. Enter `=LET(été,11,ÉTÉ)` and `=LET(été,11,été)`. Record the formula text Excel keeps, including any change in spelling. In each formula select the last name and press F9. Record the draft and result after Enter. In a fresh copy type `ÉTÉ` over the final name and press F9 on that selection **before Enter**. Repeat without the workbook name. [DNA Calc's two readings](../selected-name.md#f9-reads-47-instead-of-the-local-11) differ between those drafts.
