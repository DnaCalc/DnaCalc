# The book list still contains pupils’ private payment details after the school deletes the office column

**High · unintended disclosure.** Anyone given the saved workbook can read all three private entries. The sheet looks clean even when the sender reopens it to check. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`. All data in these examples is fictional.

1. In a fresh session open [office40.xlsx](cases/office40.xlsx). Register is the only sheet. A:C lists pupils, classes and books. D contains ordinary text for office use.
2. Select [D1:D4](cases/selbooklist40a.png), including the heading. Press Delete. Click C5 and check that the total is still 12.
3. Choose File → Save As. Open [the download](cases/booklist40b.xlsx) in a fresh session. Select D2 and check [the cell and formula bar](cases/rebooklist40b.png). Save As again.
4. Open either download as a ZIP archive. Read `xl/sharedStrings.xml` and search for `Hardship`. To check the entire list from a terminal, run `unzip -p booklist40b.xlsx xl/sharedStrings.xml` on the attached example.

**Observed.** Both the first copy and [the second download](cases/booklist40bagain.xlsx) contain the following text in full.

- G01 - Consider fee waiver of 3500
- G02 - Reversed payment under review
- G03 - Hardship fund approved 6500

The worksheet XML has no D cells left. No cell uses the three text entries at indexes 6, 9 and 11 in the shared string list. The heading “Office only” is also still there.

**Expected.** A copy saved after clearing the private column should omit the deleted text or tell the sender that recipients can still read it. The Grid guide in `docs/user/classic-grid.md` describes Delete as clearing the selected contents. The privacy concern is that all three entries go out in the file even though the visible check passes.

**Frequency.** 2/2 fresh opens through a second download. In the first I used Undo and Redo after Delete. In the second I made no further edit. In two additional fresh opens I right-clicked the D heading and chose Delete instead. [The column disappeared](cases/sendcol40y.png) and [all three texts remained](cases/col40y.xlsx).

**Comparisons.** In a fresh session I copied A1:C5 from the original, chose File → New, pasted at A1 and saved. [That copy](cases/out40.xlsx) retained `=SUM(C2:C4)` and 12 with none of the private entries. In another new workbook I entered the full list including D, then cleared D1:D4 before the first save. Neither download from that test contained the three entries.
