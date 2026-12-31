# Adding a skin anchor can overwrite a saved simulation result

**High — the guide explicitly says an in-place save is safe.** Linux CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Skinning guide at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Put the CLI on PATH. In an empty directory copy [draw1.xlsx](cases/draw1.xlsx) and [draw0.xlsx](cases/draw0.xlsx), or make them with [bind-draw.py](cases/bind-draw.py) and the release 0.3.1 wheel. Both are manual workbooks with completed results. Only draw1 has calculation on save enabled.
2. Run `dnacalc text draw1.xlsx`. Note A2, a random draw, and A3, the draw multiplied by 200. B1 is an unrelated constant.
3. Follow the section on bindings in `docs/guide/skinning/index.html`. Run `dnacalc skin bind draw1.xlsx Sheet1!B1 --out bound1.xlsx --json`, then `dnacalc text bound1.xlsx`. Use text to inspect stored results without requesting a calculation.
4. Repeat using draw0.xlsx and bound0.xlsx. To test the guide’s same-file advice, use a disposable copy of draw1.xlsx called inplace.xlsx. Run `dnacalc skin bind inplace.xlsx Sheet1!B1 --out inplace.xlsx` and read it with text.

**Observed** — Binding B1 changes the saved draw from 0.3605279316113197 to 0.9472199586842105 and A3 from **72.11 to 189.44**. The in-place run replaces the original values too. The report gives the binding and saved file without mentioning recalculation. The control keeps both original values. Neither workbook changes calculation mode.

A second example uses [payment.xlsx](cases/payment.xlsx), where a script changed a rate to 11.5% without updating the payment. Binding Sheet1!A1 changes the stored B4 payment from 2,289.67 to 2,666.07. This is the correct recalculation, but the reader was promised that binding would leave the cells alone.

**Expected** — The guide says the output may be the same file and that bind “changes no cell and no setting.” It should warn that saving a manual workbook can recalculate its formulas and replace saved results. Authors who need the original snapshot should bind to a separate output file.

**Reproduction** — 2/2 fresh directories with independently generated pairs, both separate and in-place saves. Both controls held. The loan example also reproduced in 2/2 fresh copies.
