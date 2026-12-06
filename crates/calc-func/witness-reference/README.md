# High-precision witness triage

Each function table contains the decoded calls on which the full witness judge and the selected
Excel reading differ. The study discrepancies admitted by dc-j9k.65 go through the same judge and
appear with their original source locator. The reference is an independent mathematical calculation.
Excel's observed bits remain the target for CalcFunc, including cases where Excel's answer deviates
from the mathematical result.

## Snapshot

The dev-profile judge used DNA Calc `714a0a5d8`, CalcFunc-Evidence `76258cca`, and an AMD EPYC
x86-64 host (2026-12-06). It matched 4,794,017 of 4,794,330 counted rows (99.99347%) and failed
313: 309 traced pairs in 9 functions and four POISSON.DIST input changes during Value2 writes
(`excluded_without_trace`). The judge reported zero unread outcomes and zero typed refusals.
The previous snapshot (`334fd20a`, 2026-11-22) failed 30,722 rows, 28,221 of them retained
study readings; those now match.

| Class | Rows | Functions | Owner |
|---|---:|---|---|
| ours-wrong | 3 | IMTAN 1, IMCOT 1 (text15), DOLLARFR 1 | dc-j9k.78 (complex text); DOLLARFR: dc-opklh |
| excel-quirk | 68 | IMTAN 54, IMCOT 13 (text15), BETA.DIST 1 | dc-j9k.78; BETA.DIST small-shape row: dc-bmoab |
| no-reference | 216 | FORECAST.ETS 123, FORECAST.ETS.CONFINT 70, FORECAST.ETS.STAT 23 | dc-mw0yz (fitted state) |
| structural, excluded | 22 | WEEKNUM 20, TEXTSPLIT 2 | excluded with evidence (dc-1943) |

There are no large deviations. The DOLLARFR row is an exact tie: the true value lies halfway
between two doubles and Excel has the even one; 24ca1795f fixed it (DOLLARFR 3,641 of 3,641).
The thresholds and classifications below apply to this snapshot.

### Lane bank rows not yet in the bank (2026-12-06)

Lanes keep differing Excel answers in `~/codex-runs/<lane>/bank-rows` until the evidence
harvester retains them; it last ran on 2026-11-23 (CalcFunc-Evidence `76258cca`). On
dna-firehorse, 84 lanes held 189,926 readable rows (514 files refused); `cargo xtask witness
discrepancies --inputs` at `dbcee0c85` found 7,623 that differ, and this triage classified them:
ours-wrong 1,062, excel-quirk 3,258, large-deviation 253, no-reference 1,405, reference-failed 10
(DB with a fractional life or period), structural the rest.
The tables are not committed (dna-firehorse `~/codex-runs/lt1/work/ref-lanes2`); harvesting is
dc-n4kx5, after which the judge trace carries these rows.

| Group | Rows | Owner |
|---|---:|---|
| ERF.PRECISE (fbl4 boundary rows): ours-wrong 1,039, excel-quirk 2,958 | 3,997 | dc-j9k.6 |
| Z.TEST, ZTEST (cs2): ours-wrong, the ERFC residual named in dc-2pfoa | 4 | dc-j9k.6 |
| FORECAST.ETS.SEASONALITY (ig1, Excel 20527 and 20625 agree) | 886 | dc-9ikqp |
| FORECAST.ETS, .STAT, .CONFINT | 138 | dc-mw0yz |
| BETADIST, BETA.DIST, BETAINV numeric (cs4, crb1, crb2, fbl4, ig5) | 471 | dc-ua443 |
| TIME | 493 | dc-wzxr3 |
| NUMBERVALUE and IM* date or time text | 272 | dc-rw9wi |
| TEXT | 227 | dc-ukqev, dc-j9k.824 |
| IMPOWER tiny operands | 73 | dc-df5cy |
| Array answers recorded as one cell, volatile functions | about 600 | dc-iww5g |
| Arguments flattened from arrays, formula probes | 149 | dc-n4kx5 |
| ACOT, ATAN2 | 21 | dc-j9k.826 |
| IMCOT, IMTAN, COMPLEX | 15 | dc-j9k.78 |
| ODDLPRICE, BESSELI, FTEST, TTEST, T.TEST | 39 | dc-9m78u, dc-j9k.825, dc-sz62k |
| Small error-kind and no-reference groups | the rest | dc-6hlvj |

The fuzz sweep files no bead for a cluster whose bead is closed (dc-32e1u), which is why
TIME, NUMBERVALUE and several other groups had no owner.

## Reproduce

```sh
cargo xtask witness judge --bank full --report judge.json --trace judge-trace.jsonl
cargo xtask witness reference --trace judge-trace.jsonl --out new-tables --report judge.json --jobs 5 --pylib <dir>
python3 -m unittest discover -s crates/calc-func/witness-reference
```

`witness reference` runs `reference.py` and then `summarize.py` on the trace (optional
`--func A,B` limits it to those functions). It refuses an `--out` directory that is not new or empty.
The scripts run under `python3 -I`, which ignores PYTHONPATH: `--pylib <dir>` names a directory
holding mpmath (for example one made by `pip install --target <dir> mpmath==1.3.0`).

Run the Python steps on Linux with mpmath 1.3.0 available. Use a fresh output directory
so a function that now matches every row does not retain an old table. The summary reconciles
decoded mismatches and unread outcomes with the actual judge report, function by function.
The optional function names after the output directory select a subset for diagnosis.

## Reading a function table

| Column | Contents |
|---|---|
| `id` | Row identity in the judge trace |
| `args` | Typed arguments as JSON, including binary64 bit patterns and array layout |
| `excel`, `ours` | Excel's recorded answer and CalcFunc's calculated answer |
| `reference` | Reference published to 25 significant digits |
| `excel_ulp`, `ours_ulp` | Absolute distance in units of the last place of the reference binade, or in subnormal spacing at and near zero |
| `class`, `detail` | Triage result and its qualification |
| `source`, `result_index`, `reading` | Source locator, selected output cell and recorded Excel environment |

Text fields use JSON string escaping without enclosing quotes. A missing distance indicates that
there is no numeric answer or applicable reference for that side.

- `ours-wrong` means Excel has the nearest-even binary64 value and CalcFunc differs.
- `excel-quirk` means Excel differs from the nearest-even value. The `both-inexact` detail counts
  cases where both answers miss that value and stay within 16 ULP.
- `large-deviation` takes precedence when either answer is more than 16 ULP from the reference.
  Cancellation can make a tiny absolute error large in ULP.
- `structural:...` records differing answer kinds, a transport exclusion, a refusal or a
  representation-only difference. A finite answer may still have a reference distance.
- `no-reference` and `reference-failed:...` record numeric pairs without a usable mathematical
  comparison. Unread outcomes have no typed pair and are counted in the summary's `unread` column.
  Transport exclusions without a trace record have their own `excluded_without_trace` column.

`text15` compares the components of complex-number text at 15 significant digits. Those rows
have no binary64 ULP distance and the summary counts them explicitly within their classes.

## Reference arithmetic

The calculations use mpmath at 60 decimal digits, with extra guard digits for cancellation.
The ROUND family starts from exact rational
values, as do DOLLARFR and DOLLARDE (the fraction truncated, the decimal scale
10^ceil(log10(denominator))), PERCENTRANK, .INC and .EXC (interpolated rank truncated to the
significance), DB (the rate rounded to three decimals) and PRICEDISC (30/360, actual/360 and
actual/365 day counts; actual/actual has no reference here). T.TEST uses Welch's real-valued
degrees of freedom for type 3. Discrete distributions use their mathematical mass and CDF, and inverse distributions
solve the reference CDF or the smaller tail with arbitrary-precision arithmetic. The incomplete
beta uses symmetry and a continued fraction. Large-shape gamma tails near the mode integrate the
density in standardized coordinates. [NIST DLMF incomplete beta](https://dlmf.nist.gov/8.17),
[NIST DLMF incomplete gamma](https://dlmf.nist.gov/8.6)

RATE and YIELD use the bank answer as a root-search starting point. An iteration's stopping
value can differ from the mathematical root. The finance references use the annuity balance,
the MIRR cash-flow equation and coupon arithmetic. [Annuity balance](https://support.microsoft.com/en-us/excel/functions/pv-function),
[MIRR](https://support.microsoft.com/en-us/excel/functions/mirr-function),
[YIELD](https://support.microsoft.com/en-us/excel/functions/yield-function)

Two RATE pairs have no real annuity root for a periodic rate above −1. Their structural
classification records the balance constraint that rules out a root.

Excel specifies the AAA family for FORECAST.ETS. The seed, automatic period selection, fitted
parameters and forecast error model also affect its results. Numeric pairs from that family
require an independently specified fit before they can be classified against a true value.
[Microsoft forecasting functions](https://support.microsoft.com/en-us/excel/forecasting-functions-reference)

## Corpus call sites

`cargo xtask compare --fixture <xlsx> --capture <capture.json> --out <dir> --call-sites` traces
the evaluation of every formula and, for each mismatched cell whose whole expression is one call of
a catalogue function, joins that call's exact operands (as typed values, the nodes CalcFml's
evaluator showed) and result to the Excel value captured for the cell. The join is proved only when
every argument node of the formula text was shown and the call node's value is the value the cell
published; a wrapper, an operator, a nested call or a cut node record is left out and counted with
its reason in `triage.json` under `call_sites`. `<dir>/call-sites.jsonl` holds the proved numeric
and text pairs in the trace shape `cargo xtask witness reference --trace` reads, with the workbook
path as `source`. Arrays, errors and logicals are counted as `proved_without_witness_encoding`.
Not done: the call sites of a call inside a wrapper (the capture holds no Excel answer for them),
and `cargo xtask corpus` does not pass the flag through yet.
