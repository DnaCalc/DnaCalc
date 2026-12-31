# Paste Transpose prints the only over-limit payment and marks both allowed payments HOLD

**High for paying from a printout.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Terminal instructions and `docs/guide/skinning/catalogue.json` at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. The amounts themselves survive. The instructions on which ones to pay change.

1. In a fresh folder put the released CLI on PATH. Copy [pay.xlsx](cases/holds72/pay.xlsx) to across.xlsx. Gold requests 350 against a limit of 300. The Pay column shows a red HOLD for any amount over its limit. Allowed checks the same amounts with ordinary formulas. There is no data validation.
2. Run `dnacalc tui across.xlsx --locale en-US` in a 126×26 terminal. From A1 use Shift+Right three times and Shift+Down three times to select A1:D4. Press Ctrl+C, Ctrl+Home, then Down six times to A7. Press `/`, type `Paste Transpose` and press Enter. Press Esc then Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc print across.xlsx --out list.pdf`, `dnacalc get across.xlsx B10 C10 D10` and `dnacalc diff across.xlsx`. Compare the two lists on the same page. Repeat from pay.xlsx with Ctrl+V instead of Paste Transpose. [paste.py](cases/holds72/paste.py) repeats both terminal sessions with Python 3 and pexpect.
4. Change only Silver’s payment with `dnacalc set across.xlsx D8 200 --out smaller.xlsx`. Run `dnacalc print smaller.xlsx --out smaller.pdf` and check Gold again.

![The top list holds only Gold. The copy below shows 350 under Gold and HOLD under Blue and Silver.](cases/holds72/across.png)

| Layout | Blue | Gold | Silver |
|---|---:|---:|---:|
| Original and [ordinary paste](cases/holds72/down.xlsx) | 500 | HOLD | 700 |
| [Paste Transpose](cases/holds72/across.xlsx) | HOLD | **350** | HOLD |
| [Only Silver reduced](cases/holds72/smaller.xlsx) | HOLD | HOLD | HOLD |

**Observed** — In the transposed copy C10 correctly tests `C8<=C9` and says FALSE. But the conditional format on B8:D8 starts at `B8>C8`. Gold’s warning now compares 350 with Silver’s 700. Reducing Silver to 200 makes Gold’s HOLD reappear. The final column compares against an empty cell. All six formulas pass diff.

**Expected** — The catalogue says Paste Transpose swaps rows and columns. The warning should follow the same limit as Allowed. Gold alone should show HOLD in both layouts, even after the change to Silver. The terminal guide should warn readers to check the conditional formatting references before using the new layout. Ordinary paste kept each comparison with its own limit. Excel’s handling of the rule is [unchecked](excel-questions.md).

**Library check** — Install the released wheel as in python.md and run [payments.py](cases/holds72/payments.py) in an empty folder to make the original and both copies. With pay.xlsx beside the program, install the npm package as in javascript.md and run [payments.mjs](cases/holds72/payments.mjs) with Node. For C# add DnaCalc.Excel in a fresh .NET 10 console project with both local packages, copy in pay.xlsx, put [Payments.cs](cases/holds72/Payments.cs) in Program.cs and run `dotnet run`. Each uses Range.PasteSpecial and checks the displayed fill.

**Reproduction** — 2/2 fresh folders per layout in the terminal, Python, Node and C#. The three libraries saved byte-identical copies for each layout. Checked 24 PDFs, the saved rules and 138 formula results.

**Other amounts** — In payments.py use limits of 300, 300 and 600. Try all combinations of 100, 200, 300 or 400 for Blue, 150, 300, 450 or 600 for Gold, and 200, 400, 600 or 800 for Silver. In each of two independent sweeps, **58 of 64** transposed lists printed at least one wrong label. Across the 192 payments, 24 over the limit printed as payable amounts and 60 within the limit printed HOLD. All 64 ordinary pastes per sweep agreed with Allowed. All 1,536 additional formulas passed diff.
