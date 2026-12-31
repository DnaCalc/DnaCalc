# Entering 125 once saves a balance of 250 and the follow-up read reports 500

**High for scripts updating a running balance.** Documentation gap in `docs/guide/LINUX.md` §2 and the agent instructions at `0534775bedf796b5afb47e639b531693aaef93b3`. Linux x64, CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. Put the CLI on PATH. Copy [book.xlsx](cases/iteration/book.xlsx) into a fresh directory. Run `dnacalc text book.xlsx`. A2 and B2 start at zero. B2 contains `=B2+A2` with automatic calculation and one iteration per calculation. Each calculation therefore adds the input once.
2. Run `dnacalc set book.xlsx A2 125 --out a.xlsx --json` and `dnacalc text a.xlsx`. Look at the saved balance.
3. Follow the agent instructions to read the dependent cell after the change. Run `dnacalc get a.xlsx B2 --json`. Compare cached and calculated values. Run `dnacalc recalc a.xlsx --out again.xlsx` and `dnacalc text again.xlsx`.
4. Starting from book.xlsx each time, run `dnacalc set book.xlsx A2 125 C2 Tuesday --out b.xlsx` and `dnacalc set book.xlsx C2 Tuesday A2 125 --out c.xlsx`. Compare both files with `dnacalc text`. C2 is a memo used by no formula.
5. Copy the untouched book.xlsx to terminal.xlsx. Run `dnacalc tui terminal.xlsx`, press Down, type 125, press Enter, Ctrl+S and Ctrl+Q. Read the file with `dnacalc text terminal.xlsx`.

| Action | Saved B2 |
|---|---:|
| Enter 125 in the terminal | 125 |
| Set A2 alone through the CLI | 250 |
| Set A2 then change the memo | 375 |
| Change the memo then set A2 | 250 |
| Recalculate the file from step 2 once | 500 |

**Observed** — All commands succeed. The [first output](cases/iteration/a.xlsx) contains 250. The read reports 250 cached and 500 calculated, leaving the file intact. The count of one calculated formula gives no indication how often it ran. The Python library also saves 125 after one entry, as shown by [counter.py](cases/iteration/counter.py) with the 0.3.1 wheel.

**Expected** — A script following the terminal example should be able to anticipate how many times an amount will be added. The CLI processes each entry and explicitly recalculates afterwards (`apps/dnacalc/src/cells.rs`). Opening and recalculating the saved file also advances this example twice. The instructions should warn that each entry can advance an iterative model, that order matters and that get's calculated result can be several steps beyond the saved one. Use text to inspect the saved balance. The extra calculations may be intentional.

**Sample check** — In `crates/calc-host/tests/fixtures`, README-circular-reference.md describes one tick per calculation. Using a fresh copy of circular-reference.xlsx, run `dnacalc set circular-reference.xlsx B2 R --out r.xlsx`, then `dnacalc get r.xlsx U1 B6 --json`. The saved state starts with 0002 and the calculated state with 0004. One R through Python's enter gives 0001.

**Reproduction** — 2/2 fresh directories, independent generated balances, terminal sessions, CLI processes and sample copies. No macros or random inputs.
