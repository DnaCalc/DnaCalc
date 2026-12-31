# A script repeating a typed 12% rate saves a monthly payment of 250,000

**High — the guides equate scripted entry with typing in the editor.** Linux x64. Guides at `0534775bedf796b5afb47e639b531693aaef93b3`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh directory put the released CLI on PATH and copy [percent.xlsx](cases/percent/percent.xlsx) to term.xlsx. This is the Python guide's loan of 250,000 for 240 months, with the rate B3 formatted as `0.00%` and the ordinary PMT formula in B4.
2. Run `dnacalc tui term.xlsx`. Move Right, Down, Down to B3. Type the digits 1 and 2, then Enter, Ctrl+S and Ctrl+Q. Check `dnacalc text term.xlsx`.
3. From the untouched original run `dnacalc set percent.xlsx B3 12 --out cli.xlsx --json`, then `dnacalc text cli.xlsx` and `dnacalc diff cli.xlsx`. Repeat with `12%` and a new output file.
4. Install the published wheel or npm archive as in the library guides. Next to percent.xlsx run [percent10.py](cases/percent/percent10.py) with Python 3 or [percent10.mjs](cases/percent/percent10.mjs) with Node. Both use enter.
5. In the unpacked C package set the paths as in `c.md`, copy percent.xlsx and [percent10.c](cases/percent/percent10.c) there, then run `cc percent10.c $(pkg-config --cflags --libs dnacalc) -o percent && ./percent`.

| Entry | B3 as a rate | B4 to the cent |
|---|---:|---:|
| Type 12 in the [terminal](cases/percent/term-bare.xlsx) | 12% | 2,752.72 |
| [CLI set](cases/percent/cli-bare.xlsx), Python or JavaScript enter, C dna_enter with 12 | 1,200% | 250,000.00 |
| Paste 12 as terminal text | 1,200% | 250,000.00 |
| Supply 12% explicitly through any of the five routes | 12% | 2,752.72 |

**Observed** — Every edited workbook passes diff. The scripts store 12 where the editor stores 0.12. The discrepancy is in entry, before the payment is calculated.

**Expected** — The Rules in `deploy/agent-skill/dnacalc/SKILL.md`, the common library README and the C header describe these calls as typing. The editor's automatic percent entry in dc-r6b20 works. The project's Excel observations in `docs/research/formula-bar-2026-12-23/README.md` distinguish typing from pasting. The instructions for scripts should make that distinction too. These calls behave like pasting the digits. Include the percent sign explicitly when translating the keystrokes into a script.

**Reproduction** — 2/2 fresh folders per route, each with separate workbooks for both inputs. Also reproduced the bare-digit result in 2/2 bracketed terminal pastes. All six terminal sessions exited normally.
