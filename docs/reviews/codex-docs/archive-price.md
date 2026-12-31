# Saving an order in the archive can halve its bill when links refresh

**High for the Linux guide’s advice to scripts.** This is a documentation gap. Retaining a relative link on a copy may be intentional. Linux x64, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. In an empty folder put the released CLI on PATH, install the published wheel as in `docs/guide/libraries/python.md` and run `python3 seed.py` with [seed.py](cases/archive52/seed.py). Current/Order.xlsx buys three units from the Prices.xlsx beside it at 150 each. Archive contains an older Prices.xlsx at 75.
2. Follow sections 2 and 6 of `docs/guide/LINUX.md`. Run `dnacalc diff Current/Order.xlsx` and `dnacalc recalc Current/Order.xlsx --out Archive/Saved.xlsx`. Repeat recalc with `--out Current/Saved.xlsx`.
3. Run `dnacalc set Current/Order.xlsx B2 4 --out Archive/Four.xlsx`. Repeat with `--out Current/Four.xlsx`. Run diff on each result. Compare the corresponding pairs with `sha256sum Current/*.xlsx Archive/*.xlsx`.
4. Run `python3 read.py` with [read.py](cases/archive52/read.py). Use only the test files in this fresh folder. The script uses Unguarded for live links to the synthetic price lists. It opens one price list at a time by absolute path, opens each order, reads B3 directly and through Range.Value2, recalculates in full and saves a separate copy.
5. Compare `dnacalc print Archive/Four-Archive.xlsx --out old.pdf` with `dnacalc print Current/Four-Archive.xlsx --out current.pdf`. Both were checked with the archive price list open.

| Order | Stored after CLI | With Current prices open | With Archive prices open |
|---|---:|---:|---:|
| Current/Saved.xlsx | 450 | 450 | 450 |
| Archive/Saved.xlsx | 450 | 450 | **225** |
| Current/Four.xlsx | 600 | 600 | 600 |
| Archive/Four.xlsx | 600 | 600 | **300** |

**Observed** — Each pair from the CLI is byte-identical. All copies use the relative target `Prices.xlsx`. The initial stored and calculated totals match. On refresh the archive copies follow the file in Archive. The lower totals survive save, print and diff. Neither price list was edited. Only one price list is open at a time.

**Expected** — If the reader means to keep today’s order, a new output name should preserve its source or the reader should know when that source changes. Explain that `--out` in another directory can redirect a relative link. A successful diff cannot establish the intended source. Saving under a new name beside the original preserved the link here. A self-contained archive needs the matching price list too.

**Reproduction** — 2/2 fresh directories, each with new sources and separate engines for every readback. Verified all 30 order PDFs, saved link values and 60 formula matches.
