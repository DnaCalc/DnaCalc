# Allowing blank payment flags in Python makes an unpaid 750 disappear

**High for collections.** Documentation gap in `docs/guide/libraries/python.md` at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, Python 3.14.4, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh directory install the released wheel as in the Python guide. Run [invoices.py](cases/unpaid37/invoices.py) with Python 3. A2:A4 holds 750, 250 and 125. The payment export uses text `"0"` for unpaid, text `"1"` for paid and a blank for review.
2. Follow “A function of your own”. The script registers three functions using the same rule. A blank needs checking, a paid invoice owes zero, otherwise the full amount is due. Column C declares the flag as `bool | None`, D as `Optional[bool]`. Column E checks for a blank in the worksheet before calling a function with `bool`. F converts numeric text with VALUE first.
3. Compare the types received for the first invoice, then the totals before and after reopening with the functions registered. Repeat with numeric flags and logical flags. The script does all three.
4. Check the saved results with `dnacalc text export.xlsx` and `dnacalc text again-export.xlsx` from linux-v0.3.0. Use text because recalculating in a separate process would need the registered functions.

| Flags in B2 and B3 | Union C5 | Optional D5 | Bool E5 | Checked F5 |
|---|---:|---:|---:|---:|
| [Text 0 and 1](cases/unpaid37/export.xlsx) | **0** | **0** | 750 | 750 |
| [Numbers 0 and 1](cases/unpaid37/numbers.xlsx) | 750 | 750 | 750 | 750 |
| FALSE and TRUE | 750 | 750 | 750 | 750 |

**Observed** — Both optional annotations pass the original string `"0"` unchanged. Python treats any nonempty string as true, so both functions mark the first invoice paid. The plain bool parameter receives False for that same cell. The third invoice shows Check in all four columns. The missing 750 persists after a full calculation, save and reopen.

**Expected** — The guide says “An annotation converts what the cell holds”. Readers who allow a blank should know that the wheel recognizes specific parameter types and silently skips conversion for these combinations. This may be intentional. For a 0/1 export, check for a blank separately and use a plain bool parameter, or convert the numeric text before passing it. Both methods kept 750 outstanding.

**Reproduction** — 2/2 fresh installations with new engines per input and reopen. Checked all 12 saved files and their CLI listings.

**Loan example** — In the same environment run [score.py](cases/unpaid37/score.py). It compares the guide's RATE_FOR with the same comparison under `float | None` and a blank check. The text score `"712"` now reaches Python as a string. The comparison raises TypeError and [the saved quote](cases/unpaid37/scores.xlsx) has #VALUE! instead of 2,289.67. A numeric 712 gives 2,289.67 in both columns and a blank gives Review. Reproduced in 2/2 fresh processes.
