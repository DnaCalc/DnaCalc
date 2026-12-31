# The terminal App shows exactly the same statement for a loss of 600 and a profit of 600

**High for anyone relying on the App to read results.** The workbook retains the right numbers. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `40ddd1ca17fc219d951dcbf101d683804d859e50`.

1. Put the released CLI on PATH. Start in a fresh folder with [loss.xlsx](cases/net44/loss.xlsx), [gain.xlsx](cases/net44/gain.xlsx), [minus.xlsx](cases/net44/minus.xlsx) and [results.json](cases/net44/results.json). The embedded App shows the net result as a single value, in a sentence and in a table. The first two workbooks use the number format `0.00;[Red]0.00`. Red marks losses.
2. Run `dnacalc skin validate results.json --workbook loss.xlsx` and `dnacalc get loss.xlsx B2 B3 B4`. In a colour terminal at 110×24 run `dnacalc tui loss.xlsx --colors workbook`. Check the three red amounts and quit with Ctrl+Q.
3. Run `dnacalc tui loss.xlsx --app --colors workbook`. Read the statement and quit with Ctrl+Q. Compare with `dnacalc print loss.xlsx --out loss.pdf`.
4. Repeat for gain.xlsx, then minus.xlsx, which adds an explicit minus sign to the negative format. Try `--colors terminal` too. To compare even the colour commands, run [colour.py](cases/net44/colour.py) with Python 3 and pexpect. It opens each copy as view.xlsx to keep the terminal title constant.

| Statement | Grid and PDF total | App result, sentence and table total |
|---|---|---|
| Loss | 600.00 in red | 600.00 in ordinary text |
| Gain | 600.00 in black in the PDF | 600.00 in ordinary text |
| Loss with explicit sign | −600.00 in red | −600.00 in ordinary text |

**Observed** — The App sends byte-for-byte identical initial displays for the loss and gain in both colour modes. January and February look the same too, at 400.00 and 200.00. The grid sends red for each loss and the PDFs draw them in red. All bindings and formula checks pass. No copying, conditional formatting or narrow fields are involved.

**Expected** — The skinning guide in `docs/guide/skinning/index.html` says a value part shows the formatted result as the worksheet shows it. The Apps section of `docs/user/README.md` recommends the view to people who need only the results. They need a way to distinguish a loss from a profit. Warn authors that the terminal App drops the colour supplied by a number format even with workbook colours enabled. Include a minus sign or parentheses for losses.

**Reproduction** — 2/2 fresh folders with [net.py](cases/net44/net.py) using libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Checked 24 terminal sessions, six PDFs and 18 formula comparisons. Browser and desktop unchecked.
