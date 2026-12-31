# What-if rules out a profit target that two prices reach

**High · misleading pricing advice.** The default analysis hides the strongest input and tells a shop that no single change can reach a net profit of 1,900. Show all finds two prices within the original range. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh blank workbook paste this at A1. Each order costs 10 to fulfil, in addition to fixed costs of 100.

   ```tsv
   Price	55
   Costs	100
   Orders	=100-B1
   Net	=B3*(B1-10)-B2
   ```
2. Select B4 and switch to What-if in a wide window. Enter `1900` as Target under Net in the picture. Press Enter. Read What matters? and What does it take?
3. Click **Show all** without changing any cell, limit or target. Read both answers again.
4. Under What does it take? click the red 60 beside Price. Click Enter in cells, switch to Grid and check B4. Undo, Redo, Save As and open the download in a fresh session. Repeat from blank with the red 50.

**Observed.** The [default table](cases/priceonea.png) calls Costs the one input of two that matters most and says “No input alone brings Net to 1900 within its range.” [Show all](cases/pricetwoa.png) immediately says Price matters most. It gives Price 50 and 60, both inside 49–61. The [curve crosses the target twice](cases/pricecurvea.png). Both [60](cases/priceenda.png) and [50](cases/priceendb.png) give 1,900 on reopening. Undo gave the original 1,925 and Redo gave 1,900.

**Expected.** Include Price in the initial comparison. At either price limit Net is 1,889, but it reaches 1,925 in the middle. That span of 36 exceeds the 20 from varying Costs. At 50 the shop earns 50 × 40 − 100, and at 60 it earns 40 × 50 − 100. Both equal 1,900. The What-if guide in `docs/design/front-end/WHAT_IF.md`, “The curve is the bar” and §3, specifically explains why equal endpoints can conceal an important change inside the range.

**Frequency.** The contradiction appeared in 3/3 fresh workbooks. Two runs continued through entering a price, history and reopening, once for each price.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh workbooks. Click Explore with the initial choices. The default still ruled out 1900. Show all offered both 50 and 60 in the same range.
