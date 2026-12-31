# Two equal loads get freight charges of 2 and 2,000

**High for billing.** Linux x64 CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and add-in sources at `07b9703acaef2f5a61e5b13712400e78ba8aad81`. Linux add-in packages v0.1.0.

1. Put the released CLI on PATH. In a fresh folder build the C# example from `docs/guide/linux/addins/csharp` following sections 1 and 2 of `docs/architecture/LINUX_ADDINS.md`. I used .NET 10 and the two downloaded packages in `~/linux-addins/packages`. From the copy of the C# project, run `dotnet build -c Release -p:RestoreSources="$HOME/linux-addins/packages" -m:4`. Put `bin/Release/net10.0/packed/FirstAddIn.xll` beside [loads.xlsx](cases/share80/loads.xlsx). Use this macro level only with a trusted build.
2. West has a load of 1,200 in B3. East has the same load written by `=TEXT(B3,"#.##0")` in B2. C2 splits 2,002 between the two branches with `=ROUND(SHARES(B2:B3)*B5,2)`. E2 repeats the split after D2 converts the text with VALUE.
3. Run these in Bash, keeping German settings throughout.

   ```sh
   args=(--addin FirstAddIn.xll --macro-level unguarded --locale de-DE --json)
   dnacalc recalc loads.xlsx --out bill.xlsx "${args[@]}"
   dnacalc get bill.xlsx B2 B3 C2 C3 C4 D2 D3 E2 E3 E4 "${args[@]}"
   dnacalc diff bill.xlsx "${args[@]}"
   dnacalc print bill.xlsx --out bill.pdf "${args[@]}"
   ```

4. Run `dnacalc set bill.xlsx B2 1200 --out numeric.xlsx "${args[@]}"`. Repeat get and print on numeric.xlsx with a fresh PDF name.

| Branch | Load on paper | Charge on paper | After VALUE | After entering 1200 |
|---|---:|---:|---:|---:|
| East | 1.200 | 2,00 | 1001,00 | 1001,00 |
| West | 1200 | 2000,00 | 1001,00 | 1001,00 |
| Total | | 2002,00 | 2002,00 | 2002,00 |

**Observed** — All seven formulas pass diff. The [saved bill](cases/share80/bill.xlsx), get and PDF agree. Checking the total alone misses a transfer of 999 from East to West.

**Expected** — The C# example describes SHARES as each number divided by the sum. A reader who sees VALUE recover 1200 from the workbook’s own text would expect half each, or a clear error if text is unsuitable. The CLI describes `--locale` as the workbook’s regional settings. The add-in guide should warn that a numeric argument can read the punctuation differently. Pass numbers to SHARES or convert regional text with VALUE first. This happens with the native Linux add-in, independently of the [library callbacks](typed-tax.md).

**Reproduction** — 2/2 fresh folders with separate builds, generated workbooks and CLI processes. [freight.py](cases/share80/freight.py) uses libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run it with Python 3 and then run [check.sh](cases/share80/check.sh) with Bash.

**Cross-check** — Build first.xll from the C example in section 2. Beside both add-ins run `dnacalc get de-DE-saved.xlsx B2 D2 F2 B6 D6 F6 --locale de-DE --addin FirstAddIn.xll --addin first.xll --macro-level unguarded` on [this sheet](cases/share80/de-DE-saved.xlsx). F uses the square root of HYPOTENUSE_SQUARED with zero as the second side. It gets 1.2 for `1.200` and 1200 for `1,200`. VALUE gets 1200 and 1.2. The second split reverses the charges. The same two splits appeared in da-DK, es-ES, it-IT, nl-NL and pt-BR. The decimal comma alone reversed them in en-ZA and fr-FR. Plain digits worked in all nine regions tested, including en-US.
