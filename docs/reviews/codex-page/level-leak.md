# Inserting a row makes a tank recording report old water levels as leaks

**High · wrong saved measurements.** A worksheet shared after the edit shows a leak falling from 23 to 2.57 in one tick. The leak actually rises from 2.3 to 2.57. The model itself still calculates correctly. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a blank workbook switch from Grid to Model map. In the add-block box type `Tap = 5` and press Enter. Add `Leak = Level / 10` the same way. Level is still missing at this point.
2. Click Stock…, type `Level`, Tab, `20`, Tab, `Tap - Leak`, Enter. In the Level panel click On the scope. Leave the clock paused.
3. Click Step twice, waiting for each tick. Click Log and check [the Level recording](cases/logbefore.png).
4. Switch to Grid. On Sheet1 right-click row heading 2 and choose Insert. Tap, Leak and Level move from B2:B4 to B3:B5. Leave the Time sheet alone.
5. Return to Model map, check the log and click Step once more. Click Keep on a worksheet. Switch to Grid, select Recording, Save As and open the download afresh. Read Recording in [the saved example](cases/logkept.xlsx).

| Tick | Expected Level | Actual leak, Level ÷ 10 | Saved column headed Leak |
|---|---:|---:|---:|
| 0 | 20 | 2 | 20 |
| 1 | 23 | 2.3 | 23 |
| 2 | 25.7 | 2.57 | 2.57 |
| 3 | 28.13 | 2.813 | 2.813 |

**Observed.** Returning to the map changed the channel to Leak and replaced the reading at tick 2. The earlier readings kept their numbers under the new heading. [The log](cases/logafter.png) and [reopened sheet](cases/logagain.png) mix two measurements in one column.

**Expected.** The Model map guide (`docs/design/front-end/book/07-model-map.md`, “Ports, scope and log”) says the port puts that block's value on the scope and Keep writes its recording. Each next Level is 0.9 × the previous Level + 5. Inserting an empty row should preserve that history. Even if tracking stops when the block moves, earlier levels must never be presented as leak readings.

**Frequency.** 2/2 fresh books with only Level on the scope through Keep. Saved and reopened the first. Also reproduced with all three signals selected. In a separate fresh control, inserting row 6 below the model kept the correct four Level readings.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh models through Keep and Save As. Each Recording sheet still listed 20, 23, 2.57 and 2.813 under Leak after inserting row 2.
