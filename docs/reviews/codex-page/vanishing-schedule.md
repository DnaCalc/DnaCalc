# One more dispatch ticket takes away the option to print the itemised bill

**Medium · dead end in App.** The clerk can still read every ticket and the correct total. The App silently drops Full schedule from Print summary. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [manifest14.xlsx](cases/manifest14.xlsx) in a fresh session. Switch to App. The table has four columns and 1,022 tickets. Its only result on the page is Freight, from G1, `=SUM(Table1[Amount])`.
2. Choose **Print summary…**, then [Full schedule · +29 pages](cases/firstcost14b.png). Check that the schedule runs through PK1022. Close the preview.
3. In Add to Table1 enter Ticket `PK1023`, Status `Done`, Site `Port` and Amount `20`. Tab to Submit and press Enter. Open Print summary again.
4. Close the preview. Use Expand all to check the last ticket, then Collapse. Check Print summary after Undo and again after Redo. Close it before each change.
5. Use File → Save As. Open [the download](cases/full14b.xlsx) in a fresh session. Check G1:G2, App and Print summary.
6. For comparison, close the preview. Choose **Edit this App**, select the Freight result and choose **Remove**. Leave the table and form in place. Choose **Use the App** and Print summary again.

**Observed.** The initial 511 tickets at 10 and 511 at 20 total 15,330. After adding 20 the App correctly shows [PK1023 and 15,350](cases/endtable14.png). Print summary now offers [only the one-page summary](cases/savcost14b.png). No explanation appears. Undo restores Full schedule and Redo removes it again. Reopening keeps all 1,023 entries and the same restriction.

Removing the Freight result alone [brings back Full schedule](cases/nobal14.png). Chrome’s PDF then contains all 1,023 ticket IDs once each, in order, [ending with PK1023](cases/pk1023pdf14.png). Undoing the removal takes away Full schedule again.

**Expected.** Keep the itemised print choice available or explain the limit and how to print the details. The App print decision in `docs/design/front-end/ledger/decisions.md` (CL-08-08) specifies a one-page summary with an optional full schedule and the number of additional pages. A size limit may be intentional. The unexplained disappearance means the clerk has to discover that editing the App can restore the option. This cutoff is specific to the attached layout.

**Frequency.** 2/2 fresh opens through adding PK1023, history, Save As and fresh reopening. Both initial PDFs contained all 1,022 ticket IDs. The comparison with Freight removed was on the second download.
