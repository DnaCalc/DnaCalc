# The JavaScript loan example quotes 11.5% when the score lookup fails

**High if the example is reused with worksheet inputs.** Documentation gap in `docs/guide/libraries/README.md`, `python.md` and `javascript.md` at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`. Linux x64, Python 3.14.4 and Node 25.8.1, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty directory install the released wheel and npm archive as in the guides. Copy [score8.py](cases/scores/score8.py) and [score8.mjs](cases/scores/score8.mjs) there.
2. Run `python3 score8.py`. It uses the guide's RATE_FOR with the score from XLOOKUP in place of the constant 712. Blue has 712, Green has 630 and Red has no record. Column G calculates the payment on 250,000 over 240 months.
3. Run `node score8.mjs`. It registers the JavaScript guide's RATE_FOR, opens the [same workbook](cases/scores/scores.xlsx), saves [quoted.xlsx](cases/scores/quoted.xlsx) and reopens it. Compare columns E through H for Red. The script also changes the ID to Blue after saving as a control.
4. Run `dnacalc text scores.xlsx` and `dnacalc text quoted.xlsx` to compare the stored results independently of function registration.

**Observed** — E3 is #N/A in both files. In Python F3 and G3 are #VALUE!. JavaScript instead saves 0.115 and **2666.07** to two places, the same quote as Green. The failure check returns undefined. Both programs give 9.25% and 2289.67 for Blue. H3, which checks for a number before calling RATE_FOR, stays #N/A for Red in both.

**Expected** — A missing score should be distinguishable from a low one. The shared guide promises the same answers in every language. It says errors are values, but the examples leave out what that means when an error reaches a custom function. Python requests a float. JavaScript receives the error as a value and the comparison falls through to the higher rate without throwing. The guide should explain that difference and tell readers to check for a numeric score before quoting. The printed example with 712 works.

**Reproduction** — 2/2 fresh directories with separate local installations and processes. Both saved quotes survived reopening.

## With an empty lookup result Python also quotes 11.5%

Same releases and the C# library from libraries-v0.3.1, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. Start in a new folder with the packages above. Run [score14.py](cases/empty-score/score14.py) with Python 3. The only lookup change is the fourth XLOOKUP argument, `""`, to leave missing scores visually blank.
2. Open the [Python result](cases/empty-score/empty-score.xlsx) with [score14.mjs](cases/empty-score/score14.mjs) using Node. For C# put [Score14.cs](cases/empty-score/Score14.cs) in Program.cs in a fresh .NET 10 console project with the local DnaCalc.Excel 0.3.1 package. Copy empty-score.xlsx beside it and run `dotnet run`.
3. Use `dnacalc text` on each file, comparing E3 through H3 for Red. All three store the empty string in E3.

Python and [Node](cases/empty-score/empty-js.xlsx) save 11.5% and 2,666.07. [C#](cases/empty-score/empty-cs.xlsx) saves #VALUE! for both. The Python float conversion treats the empty text as zero, so the exception route no longer protects the quote. The ISNUMBER check gives #N/A in all three. Reproduced in 2/2 fresh folders per language with both known scores still correct.
