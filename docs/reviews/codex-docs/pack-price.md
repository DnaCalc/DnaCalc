# Copying a quote through the C++ example cuts 1,995 to 645

**High for anyone reusing the sample to read formulas.** The last price reference changes from C35 to C3. Both are valid addresses, and all 12 formulas in the resulting workbook pass diff. Linux x64, guides and objects.cpp at `9dfabff335557760d2d969c2a675be985edb9504`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In a clean checkout follow “Excel's objects in C++” in section 2 of `docs/architecture/LINUX_ADDINS.md`, linked from section 4 of the Linux guide. Run the listed cargo xtask, cc and clang++ commands. Put the resulting objects.xll beside [quote.xlsx](cases/pack90/quote.xlsx) in a fresh folder with the released CLI on PATH. Only load the trusted local build.
2. E2 adds 34 products one by one. E3 uses SUMPRODUCT on the same rows. The first 33 cost 15 apiece and the last line is ten bulk packs at 150. F2 and F3 use the example’s FORMULA_OF. G2 and G3 use the worksheet’s FORMULATEXT.
3. Run these commands in Bash with jq. The last two commands take the returned formula as written and calculate it in the spare total cell.

   ```sh
   opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
   dnacalc recalc quote.xlsx --out priced.xlsx "${opts[@]}"
   dnacalc get priced.xlsx E2 F2 G2 H2 E3 F3 G3 H3 "${opts[@]}" >formulas.json
   jq -r '.cells[] | select(.value.type=="text") | [.cell, (.value.value|length), .value.value[-12:]] | @tsv' formulas.json
   text=$(jq -r '.cells[] | select(.cell=="Sheet1!F2") | .value.value' formulas.json)
   dnacalc set priced.xlsx G6 "$text" --out F2.xlsx "${opts[@]}"
   ```

4. Run `dnacalc get F2.xlsx F6 G6 H6 "${opts[@]}"` and `dnacalc diff F2.xlsx "${opts[@]}"`. Repeat from priced.xlsx with G2 and then F3 as the source, giving each output its own filename.

| [F2 from the sample](cases/pack90/F2.xlsx) | [G2 from the sheet](cases/pack90/G2.xlsx) |
|---|---|
| ![34 lines, copied total 645, difference 1350](cases/pack90/F2-total.png) | ![Copied total 1995, difference zero](cases/pack90/G2-total.png) |

**Observed** — E2 and E3 both give 1,995. F2 returns 255 characters ending in `+B35*C3`. G2 returns 256 ending in `+B35*C35`. The lost digit replaces 150 with 15 on ten packs. F3 returns the whole short formula and gives 1,995 when copied. Reading through the sample alone leaves E2 intact.

**Expected** — The sample describes its answer as the formula of a cell. It should return the whole formula or signal that it cannot. In `docs/guide/linux/addins/cpp/objects.cpp` the example caps the result at 255 UTF-16 units without warning. The guide discusses 255 characters for the older XLOPER, but the sample uses XLOPER12. Readers need the sample’s own limit spelled out. FORMULATEXT kept the full text in every test.

**Reproduction** — 2/2 fresh folders, separately compiled add-ins and newly generated quotes. For regeneration use the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e` and run [lines.py](cases/pack90/lines.py). Run [boundary.py](cases/pack90/boundary.py) with the same add-in for the length check. All nine inputs up to 255 characters matched. All eleven from 256 through 4,000 stopped at 255.

**Pictures** — Run `bash copy.sh` with [copy.sh](cases/pack90/copy.sh) to repeat all three copies. Direct print with the add-in exited 2 asking for calculation even after recalc. The script puts the two returned strings in F2 and F3 as literal text in separate print copies. It leaves all the price and total formulas intact. Checked the six PDFs against get on the originals and verified all 60 remaining formulas in the print copies.
