# The recommended workbook comparison hides three changed text cells

**High for file review and automated checks.** Linux CLI v0.3.0 (`f1f21a8a`), guide at `588c3093` and [the linked agent instructions](https://dnacalc.com/SKILL.md) as read on 29 December 2026.

1. Unpack the Linux command-line archive, put its directory on PATH and start Bash in a fresh folder with [old.xlsx](cases/text/old.xlsx) and [book.xlsx](cases/text/book.xlsx). Alternatively [generate them](cases/text/text-changes.py) using the 0.3.1 Python wheel.
2. In the “Workbooks in Git” section linked from `docs/user/agents.md`, use the comparison for two existing files. Run `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and then `echo $?`.
3. Run `dnacalc get old.xlsx A1 A2 A3 --json` and `dnacalc get book.xlsx A1 A2 A3 --json`. Compare the three values. Also compare the lines arrays from `dnacalc text` with `--json`.

| Cell | Old value | New value | Both text listings |
|---|---|---|---|
| A1 | Tea, literal backslash and n, Milk | Tea, line break, Milk | `"Tea\nMilk"` |
| A2 | Qty, literal backslash and t, Price | Qty, tab, Price | `"Qty\tPrice"` |
| A3 | AB12 | AB, carriage return, 12 | `"AB12"` |

**Observed** — The comparison prints nothing and exits 0. Even in JSON the two listings are identical. The separate get commands confirm three different saved strings. Neither file contains formulas.

**Expected** — The instructions recommend this command to show cell-by-cell changes. A reviewer needs to see when a code or delimiter has changed, especially for a later export. A one-line representation can distinguish literal backslashes and control characters. Until it does, readers need a warning that identical listings do not establish identical text.

**Reproduction** — 2/2 fresh directories with independently created pairs and separate CLI processes. No Git settings were changed.
