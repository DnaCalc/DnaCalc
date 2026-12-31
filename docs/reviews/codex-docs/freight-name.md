# Renaming the packed add-in doubles South’s freight charge while the totals still match

**High for automated invoices.** The CLI saves the new split and exits 0. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, linux-addins-v0.1.0 at `4bc0455d688c09b1687942ebc1d32434beb524f4`, guides and C# example at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh folder put the release CLI on PATH. Follow sections 1 and 2 of `docs/architecture/LINUX_ADDINS.md` with .NET 10, a copy of `docs/guide/linux/addins/csharp` and both released NuGet packages in `~/linux-addins/packages`. I used only the local source with `dotnet build -c Release -p:RestoreSources="$HOME/linux-addins/packages" -m:4`. The guide’s additional NuGet feed was not checked because it needs a download.
2. Put the resulting `bin/Release/net10.0/packed/FirstAddIn.xll` beside [loads.xlsx](cases/freight89/loads.xlsx). C2 and C3 use the sample’s SHARES to divide 1,200 in proportion to nine crates and three crates. Each falls back to half if the calculation fails. Run the following in Bash with the trusted local build.

   ```sh
   cp FirstAddIn.xll 'FirstAddIn (1).xll'
   cmp FirstAddIn.xll 'FirstAddIn (1).xll'
   opts=(--macro-level unguarded --json)
   dnacalc recalc loads.xlsx --out ready.xlsx --addin FirstAddIn.xll "${opts[@]}"
   dnacalc recalc ready.xlsx --out copy.xlsx --addin 'FirstAddIn (1).xll' "${opts[@]}"
   echo $?
   ```

3. Compare [ready.xlsx](cases/freight89/ready.xlsx) with [copy.xlsx](cases/freight89/copy.xlsx). Check the error stream separately from the JSON. Run diff on the copy twice, changing only the add-in name.

   ```sh
   dnacalc print ready.xlsx --out ready.pdf --addin FirstAddIn.xll "${opts[@]}"
   dnacalc print copy.xlsx --out copy.pdf --addin 'FirstAddIn (1).xll' "${opts[@]}"
   dnacalc diff copy.xlsx --addin 'FirstAddIn (1).xll' "${opts[@]}"
   dnacalc diff copy.xlsx --addin FirstAddIn.xll "${opts[@]}"
   ```

| Original name | Same bytes, duplicate download name |
|---|---|
| ![North 900 and South 300](cases/freight89/normal-crop.png) | ![North 600 and South 600](cases/freight89/copy-crop.png) |

**Observed** — Recalculation reports four calculated, zero refused, and saves the copy. The error stream says `FirstAddIn (1).dna` is missing and “No Dna Library found.” Without IFERROR the price cell gives #NAME?. With the fallback the printed instructions and both saved charges change. The renamed file passes all four formula checks. Using the original name flags both payments. Recalculating with that name restores the original file byte for byte.

**Expected** — The Linux guide describes one packed file containing everything except .NET itself. A reader making a second copy needs to know that its exact name matters. The packing section of `migration/exceldna-linux/README.md` describes an embedded .dna file named at build time. The loader looks for the name of the copy. Keep the original filename, including case, and use separate directories for versions. Check stderr before accepting the JSON result. A failed load of an explicitly requested add-in should be apparent to the calling script.

**Reproduction** — 2/2 fresh directories and independent builds. Changing only the case or adding a version suffix also gave 600 each. Moving the original name to a second directory kept 900 and 300. Verified all ten PDFs, PNGs, saved amounts and 40 matching formula results under the tested names. To repeat the controls run [freight.py](cases/freight89/freight.py) with Python 3 and the released wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then `bash test.sh` with [test.sh](cases/freight89/test.sh) beside FirstAddIn.xll.
