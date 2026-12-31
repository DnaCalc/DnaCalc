# A price list still contains the internal discount after clearing or replacing its only copy

**High for anyone sharing the edited file.** Linux CLI v0.3.0 (`f1f21a8a`), Python libraries-v0.3.1 (`acc14436`), guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`. All data here is invented.

1. Install the CLI from the Linux tarball and start Bash in a fresh folder with [prices.xlsx](cases/discount/prices.xlsx). Run `dnacalc text prices.xlsx`. There is one sheet with four cells. Only B2 contains “Wholesale discount 30%”.
2. Following “Workbook files” in `deploy/agent-skill/dnacalc/SKILL.md`, run `dnacalc set prices.xlsx B2 Standard --out public.xlsx --json`. In another copy clear the cell with `dnacalc set prices.xlsx B2 '' --out blank.xlsx --json`.
3. Run `dnacalc get public.xlsx B2 --json` and `dnacalc text public.xlsx`. Repeat with blank.xlsx.
4. Inspect the saved text table with `unzip -p public.xlsx xl/sharedStrings.xml` and `unzip -p blank.xlsx xl/sharedStrings.xml`.

**Observed** — The CLI correctly reports Standard or an empty cell. Neither listing shows the discount. Both output files still contain the exact old sentence in their shared text table, even though no cell uses it. Changing B2 once more with the Python library and saving a new copy also retains it.

**Expected** — The guide describes `text` as showing “everything a file holds”. A reader reviewing this copy before sending it needs to know that replacing or clearing a cell can leave its original text in the file, outside the listing. The shared strings example under `crates/calc-doc/tests/fixtures/d1/oxdoc/w010-shared-strings-edit` describes keeping old entries. This is a warning missing from the user instructions. For this small table, writing only the four approved values to a fresh workbook removed the discount.

**Reproduction** — 2/2 independently created originals in fresh directories. Both CLI operations, the Python resave and the fresh workbook control agreed each time. No file was sent.
