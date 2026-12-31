# What-if varies a one-day survey instead of 100 days of fitting and says the budget is safe

**High · wrong forecast saved.** A project that exceeds its budget in about 28% of the model’s runs appears to stay within budget every time. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [fitting18.xlsx](cases/fitting18.xlsx) in a fresh session with a wide window. Budget starts with 55,000 less a 100 permit, one survey day at 500 and 100 fitting days at 520. Left is 2,400. [On Uncertainty](cases/fits18.png) the permit has a range. The two jobs are below that table, with Fitting in row 6.
2. On Budget select B2 and switch to What-if. Leave the target for Left at zero. In the picture click **Unsure** below [Fitting, Rate 520](cases/pickfit18a.png). Choose **4 How sure?** and check the odds of staying within budget.
3. Switch to Grid → Uncertainty. Select B3 and check the formula bar against the job names below the table. Save As. Reopen [the saved file](cases/survey18b.xlsx) in a fresh session. Check B3 and return to Budget → What-if → How sure?
4. For comparison, change only Uncertainty!B3 to `=Uncertainty!C7`. Inspect [the two rates](cases/link18controlb.png) and repeat the forecast.

**Observed.** Adding the range moves both jobs down a row. The budget formula follows them correctly. [The new row labelled Fitting, Rate still reads C6](cases/link18openb.png), now Survey. It takes the fitting limits 468 and 572 but uses 500 as the middle value. [How sure? reports 100 of 100](cases/chance18openb.png) and an 80% range of 2,328.36 to 2,432.16 left. The wrong link and forecast survive reopening.

**Expected.** The range should follow Fitting to C7. Section 7 of `docs/design/front-end/WHAT_IF.md` says the Now formula identifies the input and follows its cell. With the permit at 100, a fitting rate of 544 uses the entire budget. At 572 the project is 2,800 over. [The comparison](cases/chance18controlb.png) shows 72 of 100 within budget and an 80% range from −2,784.74 to 7,562.64. [Comparison workbook](cases/rightfit18b.xlsx).

**Frequency.** 2/2 fresh starts through saving, reopening and the comparison. In the first run Undo removed the new range and Redo repeated the wrong link. Also seen when building the example.

**Arithmetic check.** I used the documented `DNACALC.UNCERTAIN` function for [runs 1–300](cases/fitsims18.xlsx) and counted the saved draws separately. With A as the run number, `55000 − B − 500 − 100 × C` was nonnegative 216 times. Using `55000 − B − D − 100 × 520` was nonnegative all 300 times. The 31st and 270th sorted balances matched the endpoints in each forecast.

**Applying a forecast.** In two fresh opens of the saved example, selecting the leftmost dot under How sure? for Left showed [a Survey rate of 604.2320616](cases/tryfit18b.png). Enter in cells [wrote that price to C6](cases/writefit18b.png) and [saved it](cases/savedfit18b.xlsx). Fitting stayed at 520. The trial correctly identified Survey at that stage. The mistaken link was already in the range.
