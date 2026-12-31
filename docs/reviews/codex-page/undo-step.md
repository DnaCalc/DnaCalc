# Undo advances a paused tank another tick and Redo adds a third

**High · wrong model state and saved data.** One deliberate step becomes three in a recording shared with someone else. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start with an empty book. Select Model map from the Grid menu. Choose Stock…, type `Level`, Tab, `20`, Tab, `5`, Enter. Leave the clock paused.
2. To keep a record, click On the scope in the Level panel. The fault also happens without this step.
3. Click Step once. Check tick 1, Level 25. Click the top Undo arrow once and wait. Click Redo once.
4. If recording, click Log and Keep on a worksheet. Switch to Grid, select Recording, File → Save As and open the download in a fresh page. Check Recording again.

| Action | Expected tick and level | Observed tick and level |
|---|---|---|
| Create | 0, 20 | 0, 20 |
| Step | 1, 25 | 1, 25 |
| Undo | 0, 20 | 2, 30 |
| Redo | 1, 25 | 3, 35 |

The [status says Undo succeeded](cases/clockundo.png) while [the paused map shows tick 2](cases/clock1.png). Sheet1 B2 shows 35 after Redo. In the [download](cases/one-step.xlsx) Recording A2:B5 still contains all four observations on reopen. Read that sheet to see the evidence, as the live clock starts over on opening a paused model.

The Model map guide (`docs/design/front-end/book/07-model-map.md`, clock controls) says “Every button is an entry in a cell of that sheet, so Undo takes it back.” Each actual step adds 5. Undo and Redo of one step should never produce the values for two and three steps.

**Frequency.** 2/2 fresh books without the scope and again on a third fresh book with the scope, saved and reopened. Also reproduced in a tank with a leak.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts through step 3 with the log open. After a single step, Undo showed tick 2 and Redo showed tick 3. Both logs listed levels 20, 25, 30 and 35.
