# Entering DNA Calc’s own German date labels drops a March payment from the total

**High — the saved total falls from 400 to 150.** Linux x64, Python libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8a`. Guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the released wheel in an empty folder as in `docs/guide/libraries/python.md`. Run [march.py](cases/months/march.py) with `python3 march.py`. Use the guide's `de-DE` setting throughout.
2. For payments of 100, 250 and 50 on the 24th of February, March and April 2026, create dates with DATE and labels with TEXT using `TT-MMM-JJJJ`. Enter those labels into fresh cells with `book.enter`. Also calculate VALUE on each label.
3. Use SUMIF to total amounts due by 30 April, first against the original dates and then against the re-entered dates. Save and reopen. Repeat with full month names and with digits.
4. To check the [saved example](cases/months/short.xlsx) separately, run `dnacalc get short.xlsx A5 C5 E3 --locale de-DE --json`.

| Text produced | Entered value | VALUE |
|---|---|---|
| 24-Feb-2026 | 46077 | 46077 |
| 24-Mrz-2026 | **text** | **#VALUE!** |
| 24-Apr-2026 | 46136 | 46136 |

**Observed** — SUMIF skips the March payment. A5 holds 400 and C5 holds 150. The CLI confirms both cached and calculated amounts. The two controls give 400 in both columns, including when March is spelled `24-März-2026`.

**Expected** — The shared guide says the locale determines how TEXT, VALUE and entered text handle dates. A label the same locale produces for 24 March should read back as 46105. Readers exporting and re-entering dates need to know that the three-letter month is unreliable here. Retaining the original date values or using `TT.MM.JJJJ` kept all three payments. Excel's acceptance of this abbreviation was not tested.

**Reproduction** — 2/2 fresh folders, independent engines for each format and reopen. The CLI confirmed both files.

**JavaScript cross-check** — In another fresh folder follow `javascript.md`, then run [months.mjs](cases/months/months.mjs) with `node months.mjs`. It enters the displayed text of twelve dates, the 24th of each month in 2026. March is worth 250 and every other month 100. On reopening, the original total is 1350 everywhere. The second total is 1100 in de-DE and de-AT (Mrz) and nl-NL (mrt). In cs-CZ the program prints Roman month numbers I to XII and reads all twelve back as text, giving **0**. The en-GB control retains 1350. Reproduced 2/2 fresh npm installations.
