# Comparing two loan planners misses a 48,789.84 increase in the last payment

**High for reviewing a loan before sending it out.** Documentation gap in “Workbook files” and “Workbooks in Git” in `deploy/agent-skill/dnacalc/SKILL.md`, linked from `docs/user/agents.md` at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder put the released CLI on PATH and use Bash with [old.xlsx](cases/offer72/old.xlsx) and [book.xlsx](cases/offer72/book.xlsx). Both show the standard offer on 250,000 with a deposit of 50,000 at 9.25% over 36 months. Both also contain a saved scenario called Low monthly. To make the pair from scratch install the released wheel as in python.md and run [make.py](cases/offer72/make.py) with Python 3.
2. Run `dnacalc text book.xlsx`, then `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and `echo $?`. Run `dnacalc diff old.xlsx` and `dnacalc diff book.xlsx`.
3. With the wheel installed run `python3 read.py` using [read.py](cases/offer72/read.py). It opens a fresh copy for each choice, prints the saved input addresses and values, calls Show and saves the selected terms.
4. Run `diff <(dnacalc text old-Low.xlsx) <(dnacalc text book-Low.xlsx)`. Compare `dnacalc print old-Low.xlsx --out old.pdf` with `dnacalc print book-Low.xlsx --out new.pdf`.

| Offer | Balloon in B6 | First 35 payments each | Last payment | Total including deposit |
|---|---:|---:|---:|---:|
| Standard in either file | 0 | 6,383.24 | 6,383.35 | 279,796.75 |
| [Original Low monthly](cases/offer72/old-Low.xlsx) | 50,000 | 5,172.85 | 55,172.80 | 286,222.55 |
| [Revised Low monthly](cases/offer72/book-Low.xlsx) | 100,000 | 3,962.45 | 103,962.64 | 292,648.39 |

**Observed** — The first comparison prints nothing and exits 0. Even the JSON listings differ only by filename. The sole change inside the archives is the saved B6 input of Low monthly. Neither listing mentions either scenario. After choosing Low monthly the same comparison shows four changes. The smaller regular payment costs 6,425.84 more overall.

**Expected** — The guide offers the listing to see “everything a file holds”. The user guide describes saved scenarios as choices available in What-if. A reviewer needs to know that the comparison sees the current cells only. Compare each scenario’s name, changing cells and saved values separately, then show the choices on copies to compare their results. The payment calculations themselves agree with carrying the balance forward at the monthly rate and settling in month 36.

**Reproduction** — 2/2 fresh folders and processes for the whole comparison. The initial pair also compared equal in a third folder. Verified all 12 printouts against independent decimal arithmetic. All 36 formulas passed diff.
