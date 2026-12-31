# Board saves a “D, resit” lane that cannot take any pupils

**Medium · dead end.** The school can create a new grade lane and send the workbook on, but neither moving a pupil nor enrolling one in that lane works. The existing grades stay intact. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [allowed34.xlsx](cases/allowed34.xlsx). On Exams select B6. P0005 has grade C and a grant of 26. B2:B13 use a Stop list with the typed source `A*,A,B,C`.
2. Switch to Board. Lanes shows Grade and Total shows Grant. Click **+ Lane**, enter [`D, resit`](cases/introresit34a.png) including the comma, and press Enter. Press Escape.
3. Click P0005 in C. Press Ctrl+Right once. Check the two lanes and the status bar.
4. Under D, resit click **+ Card**, type `P0013` and press Enter. Check the row count and press Escape.
5. Use File → Save As. In a fresh session open [the download](cases/resit34b.xlsx), select B6, switch to Board and repeat step 3.

**Observed.** Board adds the lane without a warning. Only when moving the pupil does the [validation refusal](cases/whyresit34a.png) appear. [P0005 stays in C](cases/movedresit34a.png). The second attempt [clears the new pupil field](cases/moreresit34b.png) with the same refusal. The table still has 12 pupils. [On reopening](cases/regresit34b.png) the Grade list still ends at C, while [the saved Board offers D, resit](cases/backresit34b.png) and again refuses the move.

**Expected.** Under “Choices, and where they are kept”, `docs/design/front-end/BOARD.md` says a new lane is added to the column’s typed list of allowed values. If the comma prevents storing the grade as one choice, tell the user when naming the lane and let them change it. A lane that offers + Card should accept the grade it displays.

**Frequency and control.** 2/2 fresh opens through both refusals, Save As, fresh reopen and another refused move. In the first run Undo removed the lane and Redo restored it with the same unchanged rule. In a fresh control I omitted only the comma. [D resit reopened with both pupils](cases/backresit34c.png) and the 26 grant. In [that file](cases/resit34c.xlsx) the list includes D resit, extends to B14, and B6 and B14 both hold the new grade.
