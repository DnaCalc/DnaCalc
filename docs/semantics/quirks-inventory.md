# Excel quirks inventory readings

The [inventory index](quirks-inventory.tsv) maps all 381 questions from the
[October 2026 review](../architecture/review-2026-10/pro/5-excel-quirks-answer.md)
to atlas topics. Each row includes the original source line, the recorded
worksheet results when available, and the owner of any remaining Excel
operation. The claim ID uses the original probe ID.

| Status | Probes | Evidence |
|---|---:|---|
| Measured | 240 | The worksheet case or its Formula2 entry was observed. |
| Partly measured | 54 | The current worker or independent snapshots supplied part of the requested evidence. |
| Existing claim | 2 | A006 and A008 use the [numbers-at-the-edges readings](numbers-at-the-edges.md). |
| Requires an Excel session | 85 | The required operation or workbook profile is outside the sheet-case route. |

The 294 measured or partly measured probes supplied 788 typed values and six
Formula2 entry refusals across 297 layouts. Touchstone used Excel
16.0.20625.20142 on AMD Ryzen 7 4800H, environment `00851215b6f4`.
The worker reported Compatibility Version 2, the 1900 date system, and
PrecisionAsDisplayed off. Its locale controls gave `R1.25` for
`DOLLAR(1.25,2)` and admitted `DATEVALUE("2024/12/31")`. Both other numeric
date orders were refused. The worker reported `.` and `,` as its active
decimal and grouping separators. Rows that request other locale settings
remain partial.

Each request used scratch sheets and bulk priority. The index cites the
Touchstone request IDs. Raw formulas, typed results, spill members and
entry exceptions are in
`dna-firehorse:~/codex-runs/na4/quirks-*-batch-*.json`. The
[canaries](quirks-inventory.canaries.json) keep selected replayable
layouts and readbacks. The six entry exceptions retain the HRESULT
`0x800A03EC`.

## Selected claims

| Claim | Excel worksheet observation |
|---|---|
| `QUIRK.A007` | `1E307*100` and `SQRT(-1)` return `#NUM!`. `1/0` returns `#DIV/0!`. |
| `QUIRK.E013` | Formula2 refuses `=IFERROR(1+,7)` on entry. A separate probe of that cell gives ISBLANK true. |
| `QUIRK.T036` | `REGEXEXTRACT("ab",".*?",1)` spills five columns with the texts `""`, `"a"`, `""`, `"b"`, `""`. |
| `QUIRK.R036` | `SUM(S1:S3!A1)` gives `#VALUE!`. FORMULATEXT reports `=SUM(S1:'S3'!A1)`. Quoting the entire span as `SUM('S1:S3'!A1)` gives 6, as does adding three explicit references in SUM. The live sheet insertion remains open. |
| `QUIRK.Y012` | In the sampled Formula2 layout, `EOMONTH(A1:A2,0)` returns `#VALUE!`. |
| `QUIRK.Y036` | The one-parameter named LAMBDA `Depth` returns 8, 512 and 4096 for those recursion inputs. |
| `QUIRK.S017` | All three RANK.EQ and RANK.AVG calls using a literal second argument `{4,4,3}` are refused by Formula2 entry. |
| `QUIRK.N001` | The workbook name `TaxRate` evaluates to 10 on Sheet2. The local name with the same spelling evaluates to 20 on Sheet1. |
| `QUIRK.N006` | ISREF is false for the constant name and true for the absolute reference name. SUM of the two names gives 84. |
| `QUIRK.N007` | In two fresh layouts the INDEX-based name returns a reference in each. SUM of that reference gives 20 with the selecting cell set to 2 and 30 with it set to 3. Changing a cell in the same workbook belongs to dc-m9d0c. |

## Engine replay

CalcEngine recalculated the authored layouts through CalcFml with the
recorded calendar, compatibility version and separators. Its formula
sources used the catalogue's file spellings and the dynamic worksheet
form. CalcVerdict compared the typed anchors and full spills.
**772 of 794 submitted probes matched (97.23%).** Five compared values
differed and nine calculations returned typed refusals. The six Excel
entry exceptions and two unjudged direct entry or clock reads are
included in the denominator. The 14 differing or refused rows are in
`dna-firehorse:~/codex-runs/na4/bank-rows/quirks-replay-*.json`.

| Evidence | Owner |
|---|---|
| Four R036 and G025 readings involving an unquoted cell-like sheet name | dc-0qa7k |
| EOMONTH range lifting in Y012 | dc-1yqlq |
| The regex empty-match sequence in T036 | dc-mnvil |
| Three SUMIF criteria and error readings in G013 and G014 | dc-dcyl4 |
| The two named LAMBDA depth refusals in Y036 | dc-7mbwd |
| FLATTEN availability in the CV2 probe of Y051 | dc-nk93 |
| Unsaved workbook identity in C013 and calculation-mode facts in C016 | dc-m9d0c |

The two host-fact refusals come from the public CalcEngine replay, which
had no workbook or application facts provider. Their full-host comparison
and the unmeasured Excel operations are owned by dc-m9d0c.
