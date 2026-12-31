# Two lot numbers become one and the shop finds a refund for its latest sale

**High · lost identifiers and wrong receipt.** A clerk looking up the last lot gets a 14.25 refund from another till instead of the sale for 28.50. The net cash total still balances. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh session open [counterlots43.xlsx](cases/counterlots43.xlsx). On Lots there are two slips with an empty row between them. The four existing till and lot codes are text. Select [C4](cases/readylots43b.png) and check the full number in the formula bar.
2. Switch to **Counter**. Enter these three slips in order, using Tab between fields and clicking **Submit** after each row. Enter the digits exactly as shown, without apostrophes. Stay in the form throughout.

   | Slip | Till | Lot | Receipt |
   |---|---|---|---:|
   | S03 | `008` | `20701000000002107` | 42.75 |
   | [S04](cases/inS04lots43b.png) | `07` | `20701000000002108` | -14.25 |
   | [S05](cases/inS05lots43b.png) | `007` | `20701000000002109` | 28.50 |

3. Check the table beside the form. Switch to Grid. Select C6 and C7 in turn and compare G2:G3 with G6:G7. Click Undo once and Redo once.
4. Choose File → Save As. Open [the download](cases/lots43b.xlsx) in a fresh session and inspect the same cells.

**Observed.** S03 keeps all digits. [The form confirms all three additions](cases/outS05lots43b.png), but the last two tills both become 7. Both lots become the same number, `20701000000002100`. [On reopening](cases/backlots43b.png), G4:G5 count five slips and only four distinct lots. Looking up the last lot in G1 with XLOOKUP finds S04 and −14.25. Reading the last row directly gives S05 and 28.50. The original identifiers cannot be recovered from the file.

**Expected.** Each new entry should preserve the codes as S03 does, or warn before dropping digits. Five distinct lots should survive. Both lookups should return S05 and 28.50. Net sales are correctly 15 + 20 + 42.75 − 14.25 + 28.50 = 92 either way.

**Frequency.** 2/2 fresh opens through saving, reopening and resaving. In the first run I also checked Undo and Redo. Undo removed S05, leaving 63.50. Redo brought back the collision. The same loss appeared in a register starting with 2,103 slips and four blank rows.

**Control.** In one fresh open of the original file, prefix every Till and Lot in step 2 with an apostrophe, for example `'007` and `'20701000000002109`. [On reopening the download](cases/backlots43d.png), all five lots were distinct. The lookup gave S05 and 28.50.

**Formatting the gap.** I also selected B2:C4 in the starting file, chose Home → Number Format → Text and saved [this copy](cases/fixedlots43.xlsx) before adding any slips. Its blank B3 and C3 now have the same Text format as the four codes. In 2/2 fresh opens of this copy, steps 2–4 [still lost the digits](cases/backlots43c.png). The saved C5 contains text with a quote prefix and General format. C6 and C7 contain numbers. No validation lists or percentage fields are involved.
