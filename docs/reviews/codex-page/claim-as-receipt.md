# Removing the Claims page carries an unsent 650 payout into a new receipts form

**High · wrong payment saved.** A form for money coming in opens with all four entries from a removed form for money going out. One click on Submit raises cash by 650. Paying the claim would lower it by 650. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [cashdesk30.xlsx](cases/cashdesk30.xlsx) in a fresh session. On Recoveries select H4. Cash is 5,000 − 1,375.50 paid + 1,255.50 received = 4,880.
2. Choose App → Claims. In **Add to ClaimsOut**, enter Reference `C04`, Status `Sent`, Policy `East` and Amount `650`, pressing Tab after each. Leave [the claim](cases/oldclaim30b.png) unsubmitted. Check Summary, then return to Claims.
3. Click **Edit this App**. Under Pages choose **Remove this page**. Choose **Add a page**. Set Name of this page to `Bank` and press Enter.
4. Under Tables and charts choose **Form that adds rows to RecoveriesIn**. Choose **Use the App**. Inspect Bank before typing anything.
5. Click Submit once without editing the fields. Check Page 1. Choose File → Save As, open [the download](cases/postedclaim30b.xlsx) in a fresh session and check row 5 of each sheet and Recoveries H2:H4.

**Observed.** The newly created [Add to RecoveriesIn form](cases/prefill30b.png) already contains C04, Sent, East and 650. No row is written until Submit. The App then [confirms row 4 of RecoveriesIn](cases/postedbank30a.png). On reopening, [Recoveries contains C04](cases/balance30b.png) and [Claims ends at C03](cases/claimcheck30a.png). Received has risen to 1,905.50 and cash to **5,530**. Both original tables still exist under their original names.

**Expected.** Bank should open empty. A draft belongs to the form where it was entered. The entry form section of `docs/design/front-end/MINI_APPS.md` says the form adds a row to its table and retains unsubmitted work across visits to other pages. No recovery has been entered. Cash should still be 4,880 when Bank opens, with no claim ready to post there.

**Frequency.** 2/2 fresh starts through submission, save, fresh reopen and resave. In the first run Undo after Submit brought cash back to 4,880 and Redo raised it to 5,530. The two saved App definitions in `customXml/item1.xml` use the same part identifier, `cell-3`, for the old and new forms.

**Control.** From a fresh start, skip only Remove this page in step 3. [Bank opens empty](cases/prefill30c.png). Returning to Claims and submitting the retained draft there [pays C04](cases/claimctrl30c.png). [The reopened balance](cases/ctrlbalance30c.png) in [that copy](cases/properclaim30c.xlsx) is 4,230, a difference of 1,300.

**Replacing only the form.** In two more fresh opens I entered C05, Sent, South and 315.75 in Claims. In Edit this App I selected **Add to ClaimsOut**, clicked **Remove** under Selected part, renamed the existing page Bank and added the RecoveriesIn form. [The same carryover](cases/partswap30.png) happened both times. In both runs I saved **before** Submit. Reopening [that file](cases/unsent30.xlsx) afresh left both ledgers unchanged, cash 4,880 and [Bank empty](cases/backbank30.png).
