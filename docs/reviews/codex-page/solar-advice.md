# Notebook leaves “Accept” unmarked after the loan estimate turns into a 24,446.88 loss

**Medium · misleading advice in Manual mode.** Grid marks the old result immediately. The open Notebook omits its usual warning on the old savings and recommendation until the buyer visits another Notebook. The status bar still says Calculate. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [goahead31.xlsx](cases/goahead31.xlsx) in a fresh session. Leave calculation on Manual. On Solar select B12 and press F9 to calculate the opening values.
2. Switch to Notebook. **Decision** shows 140.69 spare each month, 5,313.12 net over 48 months and Accept. From the top-right view menu choose **Side by side with → Grid**.
3. In Grid change B12, Energy saved, from 1970 to `1350` and press Enter. Wait for B13 to be crossed out. Compare [the two panes](cases/savings31b.png). Click the background of the Recommendation formula in the Notebook pane.
4. Before calculating, use the Notebook name menu at top left to switch from Decision to Upkeep and back to Decision. Compare the same three results. Now press F9 and save a copy.

**Observed.** [Activating Decision](cases/activate31b.png) still shows 140.69, 5,313.12 and Accept without any indication beside them that they are old. [Switching away and back](cases/afteradv31b.png) adds “previous result” to all three, with no further edits or calculation. F9 [changes Accept to Reconsider](cases/recalced31b.png). Both saved copies after F9 have the correct result.

**Expected.** Holding the numbers until F9 is appropriate. Mark them when they become stale, just as the very same Notebook does after a round trip. The user guide in `docs/user/README.md`, “Where the buttons are”, explains the general Calculate notice. That notice alone cannot tell the reader which figures have changed. Here the financing cost and term are still good. The new monthly margin is 1,350 − 1,829.31 = −479.31. With 30 for maintenance, the 48-month net is **−24,446.88**.

**Frequency and controls.** 2/2 fresh opens through F9 and saving. In another fresh open I omitted only F9 in step 1. The initial “Saved value” labels changed to “Previous result” immediately on editing. In a further fresh session I switched Formulas → Calculation Options to Automatic before step 1’s F9. [Both panes updated immediately](cases/savings31c.png).

## The App marks one stale figure and leaves the other two looking current

1. Open [the same model with an App](cases/proposal31.xlsx) afresh. Select Solar B12 and press F9. Switch to App.
2. Replace Energy savings with `1350` and press Enter. Wait two seconds and compare the three results below Debit.
3. Choose **Print summary…**, check the preview, then click Close. Compare the same results again before pressing F9.

In 2/2 fresh starts [Before maintenance carried “Previous calculation”](cases/beforeprint31b.png), but 5,313.12 and Accept had no such label. The preview marked all three. So did [the same App after Close](cases/returnedapp31b.png). [F9 gave −24,446.88 and Reconsider](cases/afterapp31b.png). The second saved copy reopened with both correct values. All three results depend on the changed savings, so the warning should appear on all three as soon as the new amount is entered.
