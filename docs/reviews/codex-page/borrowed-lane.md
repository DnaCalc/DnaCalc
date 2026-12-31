# Saving a new jobs workbook includes an internal label from another workbook

**High · unrelated information in the saved file.** An internal case label goes into a jobs file even though the jobs Board looks clean. Someone with just that file can see the label by turning the jobs into a table. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start fresh. Paste this at A1 and press Ctrl+T, Enter to make Table1.

   ```tsv
   Case	Status	Hours
   Case A	Review	3
   Case B	Check	5
   Case C	Review	2
   ```
2. Select B2, switch to Board and click **+ Lane**. Enter `Internal review 842`, press Enter, then Escape. Leave [the new lane](cases/lanename.png) empty.
3. Click **File → New**. Paste these jobs at A1. Leave them as ordinary cells.

   ```tsv
   Job	Status	Hours
   Sweep	Open	3
   Wash	Done	4
   Paint	Open	2
   ```
4. Select B2 and switch to Board. Save As for a [comparison copy](cases/noedittable.xlsx). Choose Hours for Total. Check Open 5 and Done 4. Save As again. Keep [this second download](cases/jobstable.xlsx).
5. Open only the second download in a fresh browser session. Check Board, then return to Grid. Click A1 and press Ctrl+T, Enter. Return to Board.

**Observed.** [Only Open and Done show on reopen](cases/againtable.png). Making Table1 [reveals Internal review 842](cases/jobsrevealed.png). The label was already in the download before conversion, in `customXml/item1.xml` under Board → Table1 → added. The comparison copy contains no such text. The three job rows and hours are correct. I found no case rows in the jobs sheet.

**Expected.** File → New should start an independent workbook. Selecting Hours should save the jobs Board's own choices only. The Board guide in `docs/design/front-end/BOARD.md`, “Choices, and where they are kept”, describes added lanes as belonging to the list in the workbook. No one copied the case table or its settings.

**Frequency.** 2/2 fresh starts through the comparison, fresh reopen and table conversion. In another 2/2 starts with both lists left as ordinary cells, the case label was visible as soon as the second Board opened and persisted after selecting Hours, saving and reopening.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** Still present in 2/2 fresh runs through the second download, a fresh open of that file and Ctrl+T. Both downloads made before selecting Hours lacked the label. Both made afterwards contained it, and [the empty lane reappeared](cases/reveal11b.png) after converting the jobs to Table1.
