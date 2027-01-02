# Does Ctrl+Enter move a reference when the destination already shows the draft?

Use Excel for Windows and an ordinary worksheet in Automatic. Record the build, region, active cell, formula bar text, calculated values and any prompts. Check the formulas and results again after saving as XLSX and reopening.

1. Put 11 and 29 in A1:A2, 3 and 7 in B1:B2, `=A1+@B:B` in C2 and `=SUM(C1:C2)` in D1. Leave C1 empty. Select C1, press Shift+Down, type `=A1+@B:B` and press Ctrl+Enter. Does C2 now read A2? Undo and Redo. Save, reopen and change A2 to 47. What do C2 and D1 show?
2. Repeat with C2 initially empty, then with C2 as in step 1 but `+0` appended to the draft. Compare the three saved formulas in C2. Repeat with both A cells initially 11.
3. On a new sheet put 5, 11, 29 in A1:A3 and 3, 7 in B2:B3. With C2 active, fill C2:C3 using Ctrl+Enter first with `=A1+@B:B`, then with `=A2+@B:B`. What does C3 read after each fill? Repeat the second fill. Compare with entering the second formula in C2 alone and pressing Ctrl+D on C2:C3.

[DNA Calc results](../enter-rows.md)
