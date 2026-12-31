# A script sees success even when dnacalc get refuses the only cell it asked for

**High — a script can pass on a missing result.** Linux x64 `linux-v0.3.0`, CLI build `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Unpack the release’s CLI tarball in a fresh directory and put the directory containing `dnacalc` on PATH.
2. Copy [refused.xlsx](cases/refused.xlsx) there. A1 uses the Python guide’s unsupported STOCKHISTORY example. B1 is `=1+2`.
3. Run `dnacalc get refused.xlsx Sheet1!A1 --json` and immediately run `echo $?`.
4. Repeat with `dnacalc get refused.xlsx A1 B1`, then with `dnacalc recalc refused.xlsx`, checking the status each time.

**Observed** — Both reads exit 0. A1 has `"provenance": "not-modelled"`, a refusal note and no value. The second read also reports 3 for B1. Recalculation counts one refusal and exits 1.

**Expected** — Both reads should signal 1 under the exit rules in `docs/guide/LINUX.md` §2, the shipped README.txt and `dnacalc --help`. Section 7 specifically directs readers to this JSON command for refusals. If a successful read means only that the report was produced, the guide needs to tell script authors to check each cell for a value before using the output. Checking the documented status or chaining commands with `&&` lets this failure through.

**Reproduction** — 2/2 fresh folders with newly generated workbooks and independent CLI processes. The attached workbook also reproduced the single-cell refusal with status 0 in 2/2 additional fresh folders.

**Additional check** — The CLI built from `588c3093` also returned status 0 and “not-modelled” for the single-cell read in 2/2 fresh folders.
