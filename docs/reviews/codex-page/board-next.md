# A quick click on Next drops the amount just typed on a Sales card

**High · lost entry, timing dependent.** The operator gets to the next deal, but the lead total and saved workbook can still contain the old amount. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start a blank book, switch from Grid to Board and choose Sales.
2. In the open Lead field type `Shop`, Enter, then `Market`, Enter, Escape.
3. Click Shop and press Enter to open the Row panel. Click Value and type `450`. Leave the caret there. [Before clicking](cases/next-in.png)
4. Click Next directly, without Tab or Enter. For a repeatable quick click, use ChromeDriver's standard Element Click on the button with XPath `//button[normalize-space(.)='Next']`. Waiting before the click is fine.
5. Check the Lead total and click Previous. Compare with typing 450, pressing Tab, waiting for the total and then clicking Next.

**Observed.** The panel moves to Market. A [status message](cases/next-out.png) says “The selection changed during this edit.” Shop's Value is blank again and Lead totals 0. With Tab the same input sticks and Lead totals 450. In a further check, changing that 450 to 800 and clicking Next kept 450 in Grid D2 and after File → Save As and reopen.

**Expected.** Leaving the field to go to the next row should commit 450 to Shop, just as Tab does. If that fails, keep the value available for correction before moving on. The Board guide (`docs/design/front-end/BOARD.md`, “Where the cards come from”) describes the panel as editing the row.

**Frequency.** 2/2 fresh Sales boards using Element Click, even waiting 650 ms after typing. Both Tab controls passed. This is sensitive to the time between button down and up. In separate trials a 45 ms press and a 120 ms press both saved the field. I have not measured how often a person using a physical mouse will hit it.

**Replay.** From the page lane, run `python3 findings/cases/replay-clicks.py next ../bundle/calc-page` with the supplied Chrome environment. A separate verification of the [replay](cases/replay-clicks.py) printed the selection warning and an empty Shop value.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** In 2/2 fresh Sales boards the Element Click on Next produced the selection warning and [Previous showed Shop with an empty Value](cases/shop11b.png). This recheck used the same fast click as step 4.
