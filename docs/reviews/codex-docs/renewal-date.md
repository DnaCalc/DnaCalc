# A worksheet function marks a current contract for renewal four years early

**High — the wrong decision is saved.** Linux x64, Python 3.14.4 and .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. In an empty folder install the published wheel as in `docs/guide/libraries/python.md`. Copy [renew.py](cases/renew.py), [standard.xlsx](cases/standard.xlsx) and [epoch.xlsx](cases/epoch.xlsx) there. The second workbook counts dates from 1904.
2. Run `python3 renew.py`. A2 uses DATE to calculate 24 December 2026. Both the sheet and the Python function request renewal only for dates before 1 January 2026.
3. Compare B2 and D2, the dates seen by TEXT and the typed function. Compare C2 and E2, their decisions. Run `dnacalc text py-epoch.xlsx` to check the saved results.
4. To repeat in C#, create a fresh .NET 10 console project with the two local packages as in the C# guide. Copy the same two inputs and use [Renew.cs](cases/Renew.cs) as Program.cs. Run `dotnet run` and check `dnacalc text cs-epoch.xlsx`.

| Input | A2 | B2 sheet date | C2 sheet decision | D2 function date | E2 function decision |
|---|---:|---|---|---|---|
| standard.xlsx | 46380 | 2026-12-24 | Current | 2026-12-24 | Current |
| epoch.xlsx | 44918 | 2026-12-24 | Current | 2022-12-23 | Renew |

**Observed** — Both languages pass a date 1,462 days early to the function in the 1904 file. Both save the inconsistent answers. The sheet supplies the date entirely through DATE. This involves no [writing of a native date](date-1904.md), table import or Range.Value call.

**Expected** — The Python and C# sections “A function of your own” say the declared parameter type converts what the cell holds. A date parameter should receive 24 December 2026 in both files. The guides should warn that this conversion assumes the standard calendar. Comparing dates on the sheet before passing the result to the function avoids this error.

**Reproduction** — 2/2 fresh folders in each language with new engines for each file. The Linux 0.3.0 text command confirmed the saved values in all four 1904 outputs.
