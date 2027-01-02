# Can one paste change headings in two tables?

Use Excel for Windows in Automatic. Record the build, region, actual headings, formulas, name definition and results at each step. Record any refusal or automatic numbering before trying the next copy.

1. Put `Robin`, `Robin`, `Finch` in A1:C1 and 11, 29, 47 in A2:C2. Create `Woods` at A1:A2 first and `Marsh` at B1:C2 second, both with headers.
2. In G1 enter `=SUM(Woods[Robin],Marsh[Robin])`. Define the workbook name `Flock` with the same formula. In G2 enter `=Flock` and in G3 `=A2+B2`.
3. Enter `=SUM(Woods[Robin],Marsh[Robin])+{0;1}` in G4 to spill down. Use the same formula as a fixed array in G6:G7.
4. From plain text paste one tab-separated row `Wren`, `Finch`, `Robin` starting at A1. Does Excel accept the entire paste? Which column of Marsh do G1, `Flock`, G4 and G6 now read? Undo and redo.
5. Change B2 to 73, calculate in full, save and reopen. Record G1:G7. What references appear in the saved name and array formulas?

Repeat in a fresh workbook, pasting A1 first and then B1:C1. If Excel refuses the single paste, keep that result separate from the two-paste comparison. [DNA Calc results](../paired-headings.md)
