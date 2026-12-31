# Following the locale advice can turn a decimal 1.5 into a saved result of 5

**High — a script can save the wrong number with no warning.** Linux x64, CLI `linux-v0.3.0` at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Agent instructions at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, also served at dnacalc.com/SKILL.md on 29 December 2026.

1. Put the release CLI on PATH. In an empty directory copy [standard.xlsx](cases/standard.xlsx) to Budget.xlsx.
2. Read “Rules” in `deploy/agent-skill/dnacalc/SKILL.md`, linked from the root README. It says formulas use English with commas “unless `--locale` says otherwise”.
3. Enter the same decimal as a literal and inside MAX, with a decimal point as a control. Run `dnacalc set Budget.xlsx A1 '1,5' B1 '=MAX(1,5)' C1 '=MAX(1.5)' --locale de-DE --out New.xlsx --json`.
4. Run `dnacalc get New.xlsx A1 B1 C1 --locale de-DE --json`.

**Observed** — The write exits 0. A1 holds 1.5. B1 takes 1 and 5 as two arguments and returns 5. C1 returns 1.5. On reopening, the cached and calculated results both say 5 for B1. A semicolon between arguments in `=SUMME(1;2)` instead causes a syntax refusal.

**Expected** — Tell readers that the locale changes numeric entries but the tested CLI still requires English formula syntax, a period for decimals and a comma between arguments. The shared library guide already makes that distinction. The problem is the advice to change formula syntax with the locale.

**Reproduction** — 2/2 fresh folders and separate write and read processes.
