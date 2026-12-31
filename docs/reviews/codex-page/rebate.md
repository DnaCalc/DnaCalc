# Entering the same rebate twice turns a second delivery into a 71,743.80 credit

**High · wrong saved invoice.** A depot expecting 76,461.93 in outstanding bills sees a credit balance of 7,596.79. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [fuelapp18.xlsx](cases/fuelapp18.xlsx) in a fresh session. On Delivery, G2:G5 all show percentages. The zero has no decimal places and the other three have two. K1 shows 51,832.09 due.
2. Choose App → Dispatch. Enter [job J05](cases/bill5in18x.png) with Status `Due`, Area `E`, When `12/30/2026 11:30`, Litres `6000`, Rate `2.194` and Rebate `6.45`. Tab out of each field. Leave off the percent sign. Click Submit.
3. In the same form enter [job J06](cases/bill6in18x.png) with the same six other entries, including `6.45`. Click Submit. Compare the two bills and open Summary.
4. Choose File → Save As. Open [the saved workbook](cases/bill18y.xlsx) in a fresh session. Check Delivery G6:H7 and K1, then return to Dispatch.

**Observed.** Both submissions succeed. J05 adds 12,314.92. [J06 subtracts 71,743.80](cases/billout18y.png). [On reopening](cases/back18y.png), G6 contains 0.0645 and G7 contains 6.45, equivalent to a 645% rebate. Both rates are still 2.194 and each Bill uses `ROUND(Litres × Rate × (1 − Rebate), 2)`. Summary counts all 52,000 litres but values all deliveries at 24,889.21.

**Expected.** The same field should interpret the same input consistently. If a percent sign is required, the form should say so before accepting a bare number. With the 6.45% used on the first entry, each bill is 6,000 × 2.194 × 0.9355 rounded to 12,314.92. The amount due should rise by 24,629.84 to 76,461.93 and all deliveries should total 108,947.93.

**Frequency.** 2/2 fresh starts through save and fresh reopen. In one run Undo removed J06 and restored 64,147.01 due. Redo brought back the credit. Both runs used the same form twice without leaving Dispatch in between.

**Control.** In a fresh session, entering `6.45%` both times produced [two equal charges and 76,461.93 due](cases/billout18z.png). Summary showed 108,947.93 for the same 52,000 litres.

In a separate fresh run I selected G2:G5, set Number Format to Percentage and saved. After reopening, all four old rebates had two decimal places. [The two new bills still differed](cases/billout18u.png) with bare `6.45`.

**Recovery.** In a fresh open of the incorrect download, I opened J06 on Board, entered `6.45%` in Rebate and pressed Tab. Undo and Redo worked from App → Summary. [After saving and reopening](cases/rebateok18.png) both jobs cost 12,314.92 and the outstanding amount was 76,461.93.
