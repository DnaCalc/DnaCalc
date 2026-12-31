# Reopening the register drops a pupil from the trip and cuts the booking from 225 to 180

**High · wrong saved register and cost.** A school booking from the saved copy would be one seat short. The pupil’s details survive below the table. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [class12.xlsx](cases/class12.xlsx) in a fresh session. The register has 12 pupils. Five have both Present and Consent, so the trip costs 225.
2. Switch from Grid to App. In Add to Table1 enter ID `S13`, Class `B`, tick Present, select Yes for Consent and click Submit. The App confirms row 13.
3. Return to Grid. Right-click the **row number 5** for S04 and choose Delete. S04 was also present with consent. Check [S13 in row 13 and the five places](cases/downpb.png). Switch to App and check [the last entry and the count of 12](cases/delpa.png).
4. Choose File → Save As. Open [the download](cases/postb.xlsx) in a fresh session. Check H1, H2 and the last row of the table. Switch to App.

**Observed.** [Grid shows four places and 180](cases/omitb.png). The last checked pupil has a 1 in E13, but row 13 has lost its table shading. [The App stops at S12](cases/apb.png) and lists 11 pupils. F9 leaves the total unchanged. Adding S14 with consent and Present [puts S14 above S13](cases/next14b.png), still leaving S13 out.

In the download, Table1 and its filter end at `A1:E12`, and the consent rule ends at D12. The file still contains S13, the formula in E13 and the cached answers 5 and 225. H1 is `=SUM(Table1[Trip])`, so recalculating against the shorter saved table omits that last 1.

**Expected.** Adding one pupil and removing one other leaves 12 data rows plus the header, through row 13. S01, S06, S10, S12 and S13 qualify. The saved booking should still be 5 × 45 = 225. The App guide in `docs/design/front-end/MINI_APPS.md` says the form appends to the table and the list follows it as rows are added.

**Frequency.** 2/2 fresh starts through reopening. Also reproduced after Undo and Redo of the deletion and saving from Grid. Undo gave six places and Redo five before saving. Deleting S04 alone in a fresh copy correctly kept all eleven remaining pupils on reopen.
