# Restore brings back the other Chrome window’s work and loses this one’s entry

**High · lost unsaved data, success reported.** Two independent budgets in one Chrome profile can both end up with the second budget’s figures. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start the page in a fresh Chrome profile. Open a second Chrome window in the same profile and navigate to the same page address. Wait until both show a blank Book1 before editing either. Use ordinary browser windows here.
2. In the first window type `115` into A1, press Enter and wait a second.
3. In the [second window](cases/window-b.png) type `220` into B1, press Enter and wait a second.
4. Return to the [first window](cases/window-return.png). Check that A1 is 115 and B1 is empty. Reload just this window. Accept the reload if prompted. Choose Restore on the bar offering one committed change.

**Observed.** [The first window now has 220 in B1 and an empty A1](cases/window-restored.png). The bar says “Restored 1 committed change and 0 held drafts.” There is no other change offered. In a follow-up, reloading the second window and restoring there also gave only B1 = 220.

**Expected.** Each window had its own Book1 and showed only its own entry. Recovery should keep both independent books available and bring back A1 = 115 in the first one. A successful recovery of the wrong book leaves the user with no indication that their own work is missing.

**Frequency.** 2/2 fresh Chrome sessions, each with two windows. In a separate fresh single-window control, entering 115 in A1, reloading and restoring brought back 115 as expected.

## Same problem after starting from a file

1. In a fresh Chrome session open [register.xlsx](cases/register.xlsx). Set C4 to 50 and press Enter. Wait a second after each edit in this test.
2. In a second window open the page at the same address. Select Restore for the offered register and dismiss the result. Enter 72 in C3. In the first window enter 91 in C2.
3. Reload the second window and choose Restore. It offers three changes and [stops after two](cases/recover-b.png) with “This command identity was already used for another command”.
4. Return to the first window. [C2 still shows 91](cases/first91.png). Reload it too and choose Restore. [Only two changes come back](cases/lost91.png). C2 has reverted to 80 and C3 now shows the other window’s 72.

This lost C2 in 2/2 fresh sessions. There was no conflict over the contents of any one cell. Each window changed a different mark. At minimum, both changes should still be recoverable.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** Both fresh two-window runs of the blank-workbook case still restored 220 in B1 in place of 115 in A1. In a separate test with three different workbooks under View → Switch Windows within one browser tab, a single reload and Restore recovered edits in all three.
