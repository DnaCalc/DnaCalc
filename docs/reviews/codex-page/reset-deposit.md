# Reset leaves a loan deposit at 30% and asks to unprotect an unprotected sheet

**Medium · dead end in App.** After the maker switches the annual rate to a formula, a clerk can change the deposit but cannot reset it. The message sends them looking for a password. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. From a fresh session open [flex9.xlsx](cases/flex9.xlsx). Select Sheet1 B4 and look at Review. [Protect Sheet is available](cases/flexstarta.png). The maker has replaced the fixed annual rate with `=E1+E2`, an 8% base plus a 2% spread, leaving its original App field in place.
2. Switch to App. Deposit is 25%, Annual rate is disabled and shows `=E1+E2`. Check Borrowed is 262500 and Payment before fee is 4363.19.
3. Change only Deposit to `30%`, press Tab and click Apply inputs. Borrowed becomes 245000 and Payment before fee becomes 3991.36. Click Reset. Check both the deposit and the bottom status bar.
4. Try Undo then Redo. With B4 still selected in Grid, open App builder. Select Annual rate and choose Remove. Add the same B4 again with the label Annual rate using Add selected cell. Choose Use the App and click Reset again.

**Observed.** [Reset leaves Deposit at 30%](cases/flexouta.png) and says [the sheet is protected and may require a password](cases/flexstatusa.png). There is no worksheet protection in the file. I could edit B4 directly in Grid. Undo took Deposit back to 25% and Redo returned it to 30%. App builder still counted Annual rate as an input. Adding B4 again classified it as a result, displayed 10.00% and [allowed Reset to restore 25%](cases/newrate9.png) without touching protection.

**Expected.** Reset should restore the editable deposit and keep the rate calculation intact. If the App requires the maker to update the old field first, identify Annual rate and its changed source. The current advice offers no way forward on this sheet.

**Frequency.** 2/2 fresh opens through Reset. Checked direct editing in one, history and rebuilding the field in the other.
