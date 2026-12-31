# After App Reset, confirming depot 007 in Grid sends the order to depot 7 and adds 600 to the bill

**High · wrong depot and price saved.** A clerk checking the restored code can change the destination and the price without typing a character. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [pack29.xlsx](cases/pack29.xlsx) in a fresh session. Select B1. [The formula bar shows `'007`](cases/beforecode29b.png). The apostrophe keeps the code as text. The price list in D2:E3 charges 250 per pallet at numeric depot 7 and 175 at text depot 007. Eight pallets cost 1,400.
2. Switch to App. Select the entire Depot entry, including the apostrophe, type `7` and press Enter. Wait for Bill to show 2,000. Click **Reset**.
3. Check [Depot and Bill](cases/resetapp29b.png). Switch to Grid and [select B1](cases/resetgrid29b.png). Choose File → Save As and open [that download](cases/restoredcode29b.xlsx) in a fresh session.
4. Select B1, [press F2](cases/editcode29b.png) and press Enter without typing. Check B1 and B3:B5. Save As and reopen [the resulting order](cases/rated29b.xlsx).

**Observed.** Reset shows `'007` in App and returns the bill to 1,400. Grid shows `007` without the apostrophe in the formula bar. B1 is still text, but its saved cell style has changed from `quotePrefix="1"` to `quotePrefix="0"`. Confirming the entry makes it numeric. [The reopened order](cases/endcode29b.png) goes to 7 at 8 × 250 = 2,000. The lookup and both prices are unchanged.

**Expected.** Reset should restore the opening entry, including the prefix that protects the two zeroes. Confirming the restored code should leave B5 TRUE and the bill at 8 × 175 = 1,400. The App design in `docs/design/front-end/ledger/clusters.md` describes Reset as restoring inputs to their opening state. The distinction between text with and without a prefix on F2 is intentional in Grid (dc-xw99r). The prefix goes missing during App Reset.

**Frequency and control.** 2/2 fresh starts, each through both saves and fresh reopens. After the confirmation in the first run Undo restored text 007 and 1,400, then Redo returned to 7 and 2,000. In a third fresh session I used Undo instead of Reset in step 2. [F2 still showed the apostrophe](cases/editcode29c.png), and [the final download kept 007 and 1,400](cases/endcode29c.png).

## The same Reset leaves a percentage format on the pallet count

1. Open [the original](cases/pack29.xlsx) fresh. In App replace Pallets with `10%` by mistake and press Enter. Click Reset.
2. Switch to Grid, select B2, save and reopen [the reset copy](cases/fraction29b.xlsx) in a fresh session.
3. Select B2 and type the two digits `10` directly, then press Enter. Check B2 and B4. Compare with the same keystrokes in B2 of the original.

**Observed in 2/2 fresh runs.** Reset restores the value 8 and the 1,400 bill, but [Pallets says 800%](cases/backnum29b.png). The saved percentage format makes the next clerk's two digits [give 10% and a bill of 17.50](cases/tenpallets29b.png). Both second downloads store 0.1 in B2.

**Expected.** Restore the original General format along with the value 8. [In the original](cases/tenpallets29c.png), the same entry gives ten pallets and 10 × 175 = 1,750.
